import java.text.SimpleDateFormat
import java.time.LocalDate
import java.util.Date
import java.util.Locale
import java.util.Properties
import java.util.TimeZone

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

val repositoryRoot = rootProject.projectDir.parentFile.parentFile
val generatedJniLibs = layout.buildDirectory.dir("generated/jniLibs")
val cppSharedJniLibs = layout.buildDirectory.dir("generated/cppShared")
val requestedTasks = gradle.startParameter.taskNames.joinToString(" ")
val nativeAbis = if (requestedTasks.contains("Emulator")) listOf("x86_64") else listOf("arm64-v8a")
val useWslRenderer = providers.gradleProperty("useWslRenderer").isPresent

// 产品版本与桌面端 build-support/product_version.rs 同一规则（YY.M.D）。
// 优先级：-PproductVersion / ZERO_BUILD_VERSION > SOURCE_DATE_EPOCH（UTC）> 本地日期。
// versionCode 用同源日期 YYMMDD，保证按天单调递增，可覆盖升级安装。
val productVersion: String = run {
    fun normalize(raw: String): String {
        val parts = raw.trim().split('.')
        require(parts.size == 3) { "product version must use YY.M.D, got \"$raw\"" }
        val year = parts[0].toIntOrNull() ?: error("product version must use YY.M.D, got \"$raw\"")
        val month = parts[1].toIntOrNull() ?: error("product version must use YY.M.D, got \"$raw\"")
        val day = parts[2].toIntOrNull() ?: error("product version must use YY.M.D, got \"$raw\"")
        require(year in 0..99) { "product version must use YY.M.D, got \"$raw\"" }
        val date = try {
            LocalDate.of(2000 + year, month, day)
        } catch (_: Exception) {
            error("product version must use a valid YY.M.D date, got \"$raw\"")
        }
        return "${date.year % 100}.${date.monthValue}.${date.dayOfMonth}"
    }
    val explicit = (findProperty("productVersion") as String?)?.takeIf { it.isNotBlank() }
        ?: System.getenv("ZERO_BUILD_VERSION")?.takeIf { it.isNotBlank() }
    when {
        explicit != null -> normalize(explicit)
        !System.getenv("SOURCE_DATE_EPOCH").isNullOrBlank() -> {
            val epoch = System.getenv("SOURCE_DATE_EPOCH").trim().toLongOrNull()
                ?: error("SOURCE_DATE_EPOCH must be a non-negative Unix timestamp")
            require(epoch >= 0) { "SOURCE_DATE_EPOCH must be a non-negative Unix timestamp" }
            normalize(
                SimpleDateFormat("yy.M.d", Locale.ROOT)
                    .apply { timeZone = TimeZone.getTimeZone("UTC") }
                    .format(Date(epoch * 1000)),
            )
        }
        else -> normalize(SimpleDateFormat("yy.M.d", Locale.ROOT).format(Date()))
    }
}
val productVersionParts = productVersion.split('.').map(String::toInt)
val productVersionCode = productVersionParts[0] * 10000 + productVersionParts[1] * 100 + productVersionParts[2]

// 签名配置从 local.properties（gitignored、机器本地）读取；三项齐备才启用 release
// 签名，否则回退 unsigned（与既有行为一致）。keytool 生成本地 keystore：
// keytool -genkeypair -keystore <path> -alias zeroweb -keyalg RSA -keysize 2048 -validity 10000
val localProperties = Properties().apply {
    val file = rootProject.file("local.properties")
    if (file.exists()) {
        file.inputStream().use { load(it) }
    }
}
val releaseKeystorePath = localProperties.getProperty("zeroweb.keystore.path")
val releaseKeystorePassword = localProperties.getProperty("zeroweb.keystore.password")
val releaseKeystoreAlias = localProperties.getProperty("zeroweb.keystore.alias", "zeroweb")
val releaseSigningReady =
    releaseKeystorePath != null && releaseKeystorePassword != null &&
        rootProject.file(releaseKeystorePath!!).isFile

// NDK 定位与 cargo-ndk 同款规则（优先 ANDROID_NDK_HOME，否则 $ANDROID_HOME/ndk
// 下最高版本）：copyCppShared 的运行时库与 buildRustNative 的 linker wrapper 同源，
// 保证 V8 静态库、最终链接与随包 libc++ 全部同 NDK 版本。
val androidHostTag: String by lazy {
    when {
        System.getProperty("os.name").contains("Windows", ignoreCase = true) -> "windows-x86_64"
        System.getProperty("os.name").contains("Mac", ignoreCase = true) -> "darwin-x86_64"
        else -> "linux-x86_64"
    }
}
val androidNdkHome: File by lazy {
    val sdkDir = localProperties.getProperty("sdk.dir")?.let(::File)
        ?: System.getenv("ANDROID_HOME")?.let(::File)
        ?: System.getenv("ANDROID_SDK_ROOT")?.let(::File)
        ?: error("未找到 Android SDK：请设置 sdk.dir 或 ANDROID_HOME")
    System.getenv("ANDROID_NDK_HOME")?.let(::File)
        ?: File(sdkDir, "ndk").listFiles { f -> f.isDirectory }
            // 版本键排序需兼容 sdkmanager 名（"27.0.12077973"）与解压 zip 名
            //（"android-ndk-r30"）——字符串排序对混合命名会选错 NDK，拷错
            // libc++_shared.so 版本（r27 缺 V8 需要的符号）。
            ?.maxByOrNull { d ->
                Regex("""r(\d+)$""").find(d.name)?.groupValues?.get(1)?.let { it.padStart(10, '0') }
                    ?: d.name.split(".").joinToString(".") { it.padStart(10, '0') }
            }
        ?: error("未找到 NDK：$sdkDir/ndk 为空")
}
val abiTriple = mapOf("arm64-v8a" to "aarch64-linux-android", "x86_64" to "x86_64-linux-android")

// V8 静态库使最终 cdylib 依赖 C++ 运行时；cargo-ndk 不会自动把 libc++_shared.so
// 打进 APK，缺失时应用启动即 UnsatisfiedLinkError。从定位到的 NDK sysroot 随包拷入。
val cppSharedByAbi: Map<String, File> by lazy {
    nativeAbis.associateWith { abi ->
        File(
            androidNdkHome,
            "toolchains/llvm/prebuilt/$androidHostTag/sysroot/usr/lib/${abiTriple.getValue(abi)}/libc++_shared.so",
        ).also { require(it.isFile) { "NDK sysroot 缺少 libc++_shared.so：$it" } }
    }
}

android {
    namespace = "com.leizm.zeroweb"
    compileSdk = 36

    // 刀㊼：构建身份注入（commit hash + 本地构建时间）——设置页「关于」可见，
    // 防旧包假验证（stale APK 假验证事故：编译失败被当成功、旧包反复验证）。
    // gradle 配置期运行 git（repo 根目录）；无仓库/传参覆盖时回退 unknown。
    val buildCommit: String = (findProperty("buildCommit") as String?) ?: run {
        val p = ProcessBuilder("git", "rev-parse", "--short", "HEAD")
            .directory(rootDir)
            .start()
        try {
            p.inputStream.bufferedReader().readText().trim().ifEmpty { "unknown" }
        } catch (_: Exception) {
            "unknown"
        }
    }
    val buildTime: String = (findProperty("buildTime") as String?)
        ?: SimpleDateFormat("yyyy-MM-dd HH:mm").format(Date())

    defaultConfig {
        applicationId = "com.leizm.zeroweb"
        // native ELF TLS（rust/targets/ 自定义 target，has-thread-local）需 bionic
        // ELF TLS 支持（Android 10/API 29+）；低于 29 无法承载 std native TLS。
        minSdk = 29
        targetSdk = 36
        versionCode = productVersionCode
        versionName = productVersion
        buildConfigField("String", "BUILD_COMMIT", "\"$buildCommit\"")
        buildConfigField("String", "BUILD_TIME", "\"$buildTime\"")
    }

    flavorDimensions += "abi"
    productFlavors {
        create("arm64") {
            dimension = "abi"
            ndk {
                abiFilters += "arm64-v8a"
            }
        }
        create("emulator") {
            dimension = "abi"
            ndk {
                abiFilters += "x86_64"
            }
        }
    }

    signingConfigs {
        if (releaseSigningReady) {
            create("release") {
                storeFile = rootProject.file(releaseKeystorePath!!)
                storePassword = releaseKeystorePassword
                keyAlias = releaseKeystoreAlias
                keyPassword = releaseKeystorePassword
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            if (releaseSigningReady) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    buildFeatures {
        aidl = true
        compose = true
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        getByName("main").jniLibs.directories.add(generatedJniLibs.get().asFile.absolutePath)
        getByName("main").jniLibs.directories.add(cppSharedJniLibs.get().asFile.absolutePath)
    }
}

androidComponents {
    beforeVariants(selector().withBuildType("release")) { variantBuilder ->
        if (variantBuilder.productFlavors.any { it.second == "emulator" }) {
            variantBuilder.enable = false
        }
    }
}

val buildRustNative by tasks.registering(Exec::class) {
    group = "build"
    description = "Build ZeroWeb Android native libraries for release and emulator validation ABIs."
    workingDir = repositoryRoot
    inputs.dir(repositoryRoot.resolve("apps/android-browser/rust"))
    inputs.file(repositoryRoot.resolve("Cargo.toml"))
    inputs.file(repositoryRoot.resolve("Cargo.lock"))
    // workspace 全量 Rust 源：cargo 的增量判定在 gradle 视野外，任何成员源码
    // 变化（如 crates/engine）都必须触发本任务重跑，否则 APK 打进旧 .so
    //（2026-12-26 实证：TLS 修复后 .so 仍旧版，crash 复现）。fileTree 排除
    // gradle/Rust 产物目录（build/、.gradle/、target/——含被锁文件，不可作 input）。
    inputs.files(
        project.fileTree(repositoryRoot.resolve("crates")) {
            exclude("**/target/**", "**/build/**")
        },
        listOf("apps/renderer", "apps/browser", "apps/android-browser")
            .map(repositoryRoot::resolve)
            .filter { it.isDirectory }
            .map {
                project.fileTree(it) {
                    exclude("**/build/**", "**/.gradle/**", "**/target/**")
                }
            },
    )
    inputs.file(repositoryRoot.resolve("scripts/android/build-native-wsl.ps1"))
    inputs.file(repositoryRoot.resolve("scripts/android/build-native-wsl.sh"))
    inputs.file(repositoryRoot.resolve("scripts/android/patches/rusty-v8-android-bindgen.patch"))
    // NDK 切换/升级必须重链：V8 静态库（android_ndk_version=30 编译）与运行时
    // libc++_shared.so 版本须一致。Gradle 对文件 input 默认按内容哈希，环境
    // 变量本身不参与 fingerprint，需显式声明为 property。
    inputs.property("androidNdkHome", System.getenv("ANDROID_NDK_HOME") ?: "")
    inputs.property("useWslRenderer", useWslRenderer)
    // 显式注入同一产品版本，保证 UA/JS 的 zero-product-version 与 APK versionName 一致。
    inputs.property("productVersion", productVersion)
    environment("ZERO_BUILD_VERSION", productVersion)
    outputs.dir(generatedJniLibs)
    doFirst {
        generatedJniLibs.get().asFile.deleteRecursively()
    }
    if (useWslRenderer) {
        require(nativeAbis.size == 1) { "WSL renderer builds require exactly one ABI" }
        // 2026-09-12：Linux/macOS 直调 .sh（env 须含 ZERO_V8_SOURCE 等六项，脚本自校验，
        // Exec 默认继承环境）；Windows 仍走 .ps1 → wsl.exe 转发壳。
        if (System.getProperty("os.name")!!.contains("Windows")) {
            commandLine(
                "powershell",
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                repositoryRoot.resolve("scripts/android/build-native-wsl.ps1").absolutePath,
                "-SourceRoot",
                repositoryRoot.absolutePath,
                "-OutputDirectory",
                generatedJniLibs.get().asFile.absolutePath,
                "-Abi",
                nativeAbis.single(),
            )
        } else {
            commandLine(
                "bash",
                repositoryRoot.resolve("scripts/android/build-native-wsl.sh").absolutePath,
                repositoryRoot.absolutePath,
                generatedJniLibs.get().asFile.absolutePath,
                nativeAbis.single(),
            )
        }
    } else {
        // V8 预编译产物由 CI 的 Prepare prebuilt V8 步骤下载并注入
        // RUSTY_V8_ARCHIVE（.a.gz URL/路径）+ RUSTY_V8_SRC_BINDING_PATH
        // （release 资产 v8-android-150.2.0）。
        //
        // 直调 nightly cargo + 自定义 target JSON（rust/targets/，native ELF
        // TLS）：std racy TLS 为每个 thread_local! 定义分配 pthread_key，
        // bionic PTHREAD_KEYS_MAX=128 在本项目规模下耗尽即 SIGABRT；native
        // TLS 需 bionic ELF TLS（API 29+，minSdk 29），linker 用 API 29
        // clang wrapper。build-std 配置见 apps/android-browser/.cargo/config.toml。
        // cargo-ndk 不支持自定义 target JSON，故弃用；产物拷贝由本任务 doLast 承担。
        require(nativeAbis.size == 1) { "cargo build runs one ABI at a time" }
        val triple = abiTriple.getValue(nativeAbis.single())
        val linkerExe = if (System.getProperty("os.name").contains("Windows", ignoreCase = true)) ".cmd" else ""
        val linker = androidNdkHome
            .resolve("toolchains/llvm/prebuilt/$androidHostTag/bin/${triple}29-clang$linkerExe")
        require(linker.isFile) { "NDK API 29 clang wrapper 不存在：$linker" }
        val tripleEnv = triple.uppercase().replace('-', '_')
        environment("CARGO_TARGET_${tripleEnv}_LINKER", linker.absolutePath)
        // 16KB 内存页对齐（Android 15+ 部分真机为 16KB page 设备，未对齐 .so
        // 会被 ROM 拒绝加载/dlopen 失败——2026-12-26 荣耀 Android 17 实报）。
        // build-std 的 std 链接同样收到该参数，无害。
        environment("RUSTFLAGS", "-C link-arg=-Wl,-z,max-page-size=16384")
        // cc-rs 依赖（ring/freetype 等）的 C 编译器：cargo-ndk 原本代设的
        // CC/AR 环境变量改由本任务注入（同 API 29 wrapper）。
        environment("CC_$tripleEnv", linker.absolutePath)
        val ar = androidNdkHome
            .resolve("toolchains/llvm/prebuilt/$androidHostTag/bin/llvm-ar")
            .let { if (linkerExe.isNotEmpty()) File("$it.exe") else it }
        environment("AR_$tripleEnv", ar.absolutePath)
        commandLine(
            listOf(
                "cargo", "+nightly-2026-11-09",
                "-Zunstable-options", "-Zjson-target-spec",
                // build-std 走命令行 -Z（cargo 的 config.toml 搜索基于 cwd，
                // 本任务 workingDir 是 workspace 根，读不到 android-browser
                // 子目录的 .cargo/config.toml；命令行传参不污染其他 cargo 调用）。
                // panic_abort 与 std 成对（std 默认 feature 关闭后依赖 unwind）。
                "-Zbuild-std=std,panic_abort",
                "build",
                "--release",
                "--target",
                repositoryRoot.resolve("apps/android-browser/rust/targets/$triple.json").absolutePath,
                // renderer 随默认 gradle 出包（V8 引擎，经预编译静态库链接）；
                // lib.rs 的 nativeRendererLinked 据此报告 true
                "--features",
                "android-renderer",
                "-p",
                "zero-android-browser",
            ),
        )
        doLast {
            // 原 cargo-ndk -o 行为：产物按 ABI 拷入 generatedJniLibs
            val src = repositoryRoot.resolve("target/$triple/release/libzero_android_browser.so")
            val dest = generatedJniLibs.get().asFile
                .resolve(nativeAbis.single())
                .resolve("libzero_android_browser.so")
            dest.parentFile.mkdirs()
            src.copyTo(dest, overwrite = true)
        }
    }
}

val copyCppShared by tasks.registering {
    group = "build"
    description = "Package the libc++_shared.so required for linking the V8 static library into the APK."
    // 来源库随 ANDROID_NDK_HOME 变化（与 buildRustNative 的重链条件一致）；
    // ABI 变化（flavor 切换）同样强制重跑——doLast 只写当前 ABI 子目录，
    // 切 flavor 后输出目录缺另一 ABI 的库，up-to-date 跳过会打出缺 .so 的 APK。
    // libc++_shared.so 以内容哈希为 input：NDK 目录切换（同路径不同版本文件）
    // 自动触发重拷（2026-12-26 r27/r30 误拷实证）。
    inputs.property("androidNdkHome", System.getenv("ANDROID_NDK_HOME") ?: "")
    inputs.property("abis", nativeAbis.joinToString(","))
    cppSharedByAbi.values.forEach { inputs.file(it) }
    outputs.dir(cppSharedJniLibs)
    doLast {
        val destDir = cppSharedJniLibs.get().asFile
        destDir.deleteRecursively()
        cppSharedByAbi.forEach { (abi, source) ->
            val dest = destDir.resolve(abi).resolve(source.name)
            dest.parentFile.mkdirs()
            source.copyTo(dest, overwrite = true)
        }
    }
}

tasks.configureEach {
    if (name.startsWith("merge") && (name.endsWith("NativeLibs") || name.endsWith("JniLibFolders"))) {
        dependsOn(buildRustNative, copyCppShared)
    }
}

dependencies {
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.compose.foundation)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.ui)
    debugImplementation(libs.androidx.compose.ui.tooling)
}

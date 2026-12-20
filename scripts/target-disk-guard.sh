#!/usr/bin/env bash
# target-disk-guard.sh — 构建/验收缓存磁盘占用守卫（磁盘无限增长防护，见 docs/rally/oom-guard.md）。
#
# 背景：长时间 rally 循环中 target/ 会持续膨胀（多 feature 组合产物、incremental
# 缓存、旧 dep-info 累积），.acceptance/ 会持续堆积历轮冻结二进制与隔离构建
# target，曾把整块磁盘跑满。本守卫在重型 make 入口（build/test/reftest/bench
# 家族）前置执行：占用超阈值时自动清理并继续，未超时零开销放行。
#
# 覆盖范围与清理策略（由轻到重）：
#   1. target/（第 1 个参数指定的目录或默认 <repo>/target；CARGO_TARGET_DIR 指向
#      的自定义 target 目录同样纳入）。阈值内 → 直接放行（du 一次，~1-2s/10GB
#      量级）；超阈值 → 先只删 <target>/*/incremental/（纯编译缓存，cargo 按
#      内容哈希重建，删除绝对安全，且通常是最大头）；复测降到阈值内则保住已
#      编译产物避免 30 分钟级冷启动重编译；仍超 → 全量清空该 target 目录。不按
#      mtime 挑产物目录删的原因：partial 清理易破坏 cargo 增量编译一致性，下次
#      构建反而产出更多中间产物。
#   2. .acceptance/（gitignore 的本地验收/证据目录）。超阈值 → 先删其中嵌套的
#      Cargo target 缓存（CACHEDIR.TAG 标记的目录，同样是可重建产物）；复测仍超
#      则按目录自身时间从旧到新删除任务目录（.acceptance/<area>/<task>），保留
#      最近 ZW_ACCEPTANCE_KEEP_DAYS 天内有改动的目录；清到阈值内或无可清目录为
#      止（仍超只提示，不阻塞）。
#   3. 仓库根 core.* 转储（历次 OOM 尸体，git 不追踪，堆积无上限）——每次执行都
#      清，不等超阈值事件。
# 磁盘剩余空间低于 ZW_TARGET_DISK_FREE_MIN_GB 时，即使 target 未超阈值也强制
# 清理（磁盘写满的代价远高于一次重编译）。
#
# 注意：守卫只在 make 入口前置运行一次，不在命令结束后复查；直接调用 cargo 的
# 脚本或手工命令不经过 Makefile 前置，需要时手动执行本脚本。
#
# 用法：scripts/target-disk-guard.sh [target_dir]   （默认 <repo>/target）
# 环境变量：
#   ZW_TARGET_DISK_LIMIT_GB        target 阈值（GB，默认 50；CI/磁盘小的机器可调小）
#   ZW_ACCEPTANCE_DISK_LIMIT_GB    .acceptance 阈值（GB，默认 20；0 禁用该项）
#   ZW_ACCEPTANCE_KEEP_DAYS        .acceptance 任务目录保留天数（默认 7）
#   ZW_TARGET_DISK_FREE_MIN_GB     磁盘剩余空间下限（GB，默认 10；0 禁用该项）
#   ZW_TARGET_DISK_GUARD=0         跳过守卫（紧急放行用，不推荐）
# 退出码：0 放行（含清理后放行）/ 1 阈值配置非法
set -euo pipefail

LIMIT_GB=${ZW_TARGET_DISK_LIMIT_GB:-50}
if ! [[ "$LIMIT_GB" =~ ^[1-9][0-9]*$ ]]; then
    echo "target-disk-guard: invalid ZW_TARGET_DISK_LIMIT_GB=$LIMIT_GB"
    exit 1
fi
LIMIT_KB=$((LIMIT_GB * 1024 * 1024))

ACC_LIMIT_GB=${ZW_ACCEPTANCE_DISK_LIMIT_GB:-20}
if ! [[ "$ACC_LIMIT_GB" =~ ^[0-9]+$ ]]; then
    echo "target-disk-guard: invalid ZW_ACCEPTANCE_DISK_LIMIT_GB=$ACC_LIMIT_GB"
    exit 1
fi
ACC_LIMIT_KB=$((ACC_LIMIT_GB * 1024 * 1024))

ACC_KEEP_DAYS=${ZW_ACCEPTANCE_KEEP_DAYS:-7}
if ! [[ "$ACC_KEEP_DAYS" =~ ^[0-9]+$ ]]; then
    echo "target-disk-guard: invalid ZW_ACCEPTANCE_KEEP_DAYS=$ACC_KEEP_DAYS"
    exit 1
fi
ACC_KEEP_MIN=$((ACC_KEEP_DAYS * 24 * 60))

FREE_MIN_GB=${ZW_TARGET_DISK_FREE_MIN_GB:-10}
if ! [[ "$FREE_MIN_GB" =~ ^[0-9]+$ ]]; then
    echo "target-disk-guard: invalid ZW_TARGET_DISK_FREE_MIN_GB=$FREE_MIN_GB"
    exit 1
fi
FREE_MIN_KB=$((FREE_MIN_GB * 1024 * 1024))

if [ "${ZW_TARGET_DISK_GUARD:-1}" = "0" ]; then
    echo "target-disk-guard: skipped (ZW_TARGET_DISK_GUARD=0)"
    exit 0
fi

PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET_DIR="${1:-$PROJECT_ROOT/target}"

# 低剩余空间探测：df 失败或非数字视为未知，不触发强制清理。
FORCE_CLEAN=0
if [ "$FREE_MIN_KB" -gt 0 ]; then
    free_kb=$(df -Pk "$PROJECT_ROOT" 2>/dev/null | awk 'NR==2 {print $4}') || free_kb=""
    case "$free_kb" in
        ''|*[!0-9]*) ;;
        *)
            if [ "$free_kb" -lt "$FREE_MIN_KB" ]; then
                echo "target-disk-guard: 磁盘剩余 $((free_kb / 1024 / 1024))GB 低于保留阈值 ${FREE_MIN_GB}GB，强制清理"
                FORCE_CLEAN=1
            fi
            ;;
    esac
fi

# du 测量失败（权限等）→ 返回 1：守卫自身故障不应阻塞开发流程。
dir_used_kb() {
    local kb
    kb=$(du -sk "$1" 2>/dev/null | cut -f1) || return 1
    case "$kb" in ''|*[!0-9]*) return 1 ;; esac
    printf '%s' "$kb"
}

# 相对路径按调用方 cwd 解析（与 cargo 对 CARGO_TARGET_DIR 的语义一致）；
# 目录存在时解析为物理路径，用于默认 target 与自定义 target 去重。
abs_path() {
    local p="$1"
    case "$p" in
        /*) ;;
        *) p="$PWD/$p" ;;
    esac
    if [ -d "$p" ]; then
        (cd "$p" 2>/dev/null && pwd -P) || printf '%s' "$p"
    else
        printf '%s' "${p%/}"
    fi
}

clean_target_dir() {
    local dir="$1" label="$2" used_kb
    [ -d "$dir" ] || return 0
    used_kb=$(dir_used_kb "$dir") || return 0
    if [ "$FORCE_CLEAN" -eq 0 ] && [ "$used_kb" -le "$LIMIT_KB" ]; then
        return 0
    fi

    if [ "$FORCE_CLEAN" -eq 0 ]; then
        echo "target-disk-guard: ${label} 占用 $((used_kb / 1024 / 1024))GB 超过阈值 ${LIMIT_GB}GB，开始分级清理 …"
    else
        echo "target-disk-guard: 低剩余空间强制清理 ${label}（占用 $((used_kb / 1024 / 1024))GB）…"
    fi

    # 第一级：只删 incremental 缓存（纯缓存，cargo 按内容哈希重建，删除安全）。
    # 覆盖 target/incremental/ 与带 --target 的 target/<triple>/incremental/。
    local inc_dirs=("$dir"/incremental "$dir"/*/incremental)
    local inc inc_kb
    for inc in "${inc_dirs[@]}"; do
        [ -d "$inc" ] || continue
        inc_kb=$(dir_used_kb "$inc") || continue
        rm -rf "$inc"
        echo "target-disk-guard: 已删增量缓存 $inc（$((inc_kb / 1024 / 1024))GB）"
    done

    # 复测：降到阈值内 → 保住已编译产物，避免 30 分钟级冷启动
    used_kb=$(dir_used_kb "$dir") || used_kb=0
    if [ "$FORCE_CLEAN" -eq 0 ] && [ "$used_kb" -le "$LIMIT_KB" ]; then
        echo "target-disk-guard: 分级清理后 $((used_kb / 1024 / 1024))GB ≤ 阈值 ${LIMIT_GB}GB，保留已编译产物，继续执行原命令。"
        return 0
    fi

    # 第二级：仍超 → 全量删除（等价 cargo clean，但自定义 CARGO_TARGET_DIR 时
    # cargo clean 会清错对象；且 cargo clean 在无 Cargo.toml 的上下文里不可用）
    rm -rf "$dir"
    echo "target-disk-guard: 删增量缓存后仍超阈值，已全量清空 ${label}，继续执行原命令。"
}

clean_acceptance() {
    [ "$ACC_LIMIT_GB" -gt 0 ] || return 0
    local acc="$PROJECT_ROOT/.acceptance"
    [ -d "$acc" ] || return 0
    local used_kb
    used_kb=$(dir_used_kb "$acc") || return 0
    if [ "$used_kb" -le "$ACC_LIMIT_KB" ]; then
        return 0
    fi

    echo "target-disk-guard: .acceptance/ 占用 $((used_kb / 1024 / 1024))GB 超过阈值 ${ACC_LIMIT_GB}GB，开始清理 …"

    # 第一级：嵌套 Cargo target 缓存（CACHEDIR.TAG 是 cargo 写入 target 根的标记）
    local tag tdir t_kb
    while IFS= read -r -d '' tag; do
        tdir="${tag%/CACHEDIR.TAG}"
        [ -n "$tdir" ] && [ "$tdir" != "$acc" ] || continue
        t_kb=$(dir_used_kb "$tdir") || continue
        rm -rf "$tdir"
        echo "target-disk-guard: 已删 .acceptance 嵌套构建缓存 ${tdir#"$PROJECT_ROOT"/}（$((t_kb / 1024 / 1024))GB）"
    done < <(find "$acc" -name CACHEDIR.TAG -type f -print0 2>/dev/null)

    used_kb=$(dir_used_kb "$acc") || used_kb=0
    if [ "$used_kb" -le "$ACC_LIMIT_KB" ]; then
        echo "target-disk-guard: .acceptance/ 清理嵌套构建缓存后 $((used_kb / 1024 / 1024))GB ≤ 阈值 ${ACC_LIMIT_GB}GB，保留任务目录。"
        return 0
    fi

    # 第二级：按时间从旧到新清理任务目录（保留 ACC_KEEP_DAYS 天内有改动的目录）。
    # 候选固定为 .acceptance/<area>/<task> 两级目录，不动顶层文件与 area 目录本身。
    local tmp
    tmp=$(mktemp "${TMPDIR:-/tmp}/zw-target-disk-guard.XXXXXX") || return 0
    local d mtime recent
    while IFS= read -r -d '' d; do
        if [ "$ACC_KEEP_MIN" -gt 0 ]; then
            if ! recent=$(find "$d" -mmin "-$ACC_KEEP_MIN" -print 2>/dev/null); then
                continue # 探测失败按活跃处理，保守跳过
            fi
            [ -z "$recent" ] || continue
        fi
        mtime=$(stat -c %Y "$d" 2>/dev/null || stat -f %m "$d" 2>/dev/null || echo 0)
        printf '%s\t%s\n' "$mtime" "$d" >> "$tmp"
    done < <(find "$acc" -mindepth 2 -maxdepth 2 -type d -print0 2>/dev/null)

    local d_kb remaining_kb=$used_kb
    while IFS=$'\t' read -r mtime d; do
        [ "$remaining_kb" -gt "$ACC_LIMIT_KB" ] || break
        d_kb=$(dir_used_kb "$d") || continue
        rm -rf "$d"
        remaining_kb=$((remaining_kb - d_kb))
        echo "target-disk-guard: 已删 .acceptance 过期任务目录 ${d#"$PROJECT_ROOT"/}（$((d_kb / 1024 / 1024))GB）"
    done < <(sort -n "$tmp")
    rm -f "$tmp"

    used_kb=$(dir_used_kb "$acc") || used_kb=0
    if [ "$used_kb" -le "$ACC_LIMIT_KB" ]; then
        echo "target-disk-guard: .acceptance/ 清理后 $((used_kb / 1024 / 1024))GB ≤ 阈值 ${ACC_LIMIT_GB}GB，继续执行原命令。"
    else
        echo "target-disk-guard: .acceptance/ 清理后仍为 $((used_kb / 1024 / 1024))GB 超过阈值 ${ACC_LIMIT_GB}GB（剩余任务目录均在 ${ACC_KEEP_DAYS} 天保留期内），继续执行原命令。"
    fi
}

# 仓库根 core.* 转储清理（每次执行；OOM 尸体 git 不追踪，堆积无上限）
shopt -s nullglob
core_files=("$PROJECT_ROOT"/core.*)
if [ ${#core_files[@]} -gt 0 ]; then
    # shellcheck disable=SC2312：du 仅供展示，失败不阻塞
    core_size=$(du -sch "${core_files[@]}" 2>/dev/null | tail -1 | cut -f1)
    echo "target-disk-guard: 清理仓库根 core.* 转储 ×${#core_files[@]}（${core_size:-?}）"
    rm -f "${core_files[@]}"
fi

# 默认 target（含第 1 个参数指定的 target）
clean_target_dir "$TARGET_DIR" "target/"

# 自定义 CARGO_TARGET_DIR：与默认 target 同一清理策略，避免绕过守卫堆积
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
    CTD_ABS=$(abs_path "$CARGO_TARGET_DIR")
    TARGET_ABS=$(abs_path "$TARGET_DIR")
    if [ "$CTD_ABS" != "$TARGET_ABS" ]; then
        clean_target_dir "$CTD_ABS" "CARGO_TARGET_DIR ($CTD_ABS)"
    fi
fi

clean_acceptance

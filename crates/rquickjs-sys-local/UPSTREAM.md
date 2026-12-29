# Local rquickjs-sys 0.10.0

The Rust bindings and build inputs come from rquickjs-sys 0.10.0, published from b567ffd29b7db3d09b4208beb05b37c63e104606. The build inputs match the source and header lists in the upstream build script. License texts are included for rquickjs and QuickJS.

The object-key-hash.patch file folds higher bits of aligned object and symbol pointers into their bucket hash. This complements the upstream fix that keeps the masked table capacity a power of two. Lookup still checks key equality. The existing QuickJS code continues to handle insertion order and weak-reference ownership.

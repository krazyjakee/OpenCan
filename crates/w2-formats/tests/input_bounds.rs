//! Public synthetic local-input corpus for #115. No original assets, filesystem
//! writes, network, external process, fuzz dependency or captured data is used.
//! These exercise the same checked readers used by data-only asset loading.

mod input_bounds {
    mod archive;
    mod fixture;
    mod image;
    mod landscape;
    mod sprite;
}

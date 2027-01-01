# Vendored `tauri-plugin-single-instance` 2.5.5

Local patch of `tauri-plugin-single-instance` 2.5.5 (Apache-2.0 OR MIT).

Upstream 2.5.5 still depends on `zbus` 5, whose standalone helper crates
(`zvariant`, `zbus_names`, `zvariant_derive`) are unmaintained after being
merged into `zbus` 6 (RUSTSEC-2026-0370, RUSTSEC-2026-0371, RUSTSEC-2026-0372).
The only local change is `src/platform_impl/linux.rs` and the Linux `zbus`
requirement: use the `zbus` 6 async API through `zbus::block_on`, preserving
the same D-Bus name, interface and forwarding behaviour.

Remove this patch and return to the registry crate when upstream ships a
release that depends on `zbus` 6.

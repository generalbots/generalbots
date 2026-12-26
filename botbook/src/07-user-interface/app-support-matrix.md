# App support by build and platform

Choose the build profile first. A feature can be compiled into a binary and still be hidden from the launcher.

## The build tiers

| Tier | Platforms | Level | Product profile | Cargo feature |
|---|---|---|---|---|
| desktop-local | linux, windows, macos | ga | .product.desktop-local | desktop-local |
| cloud | linux | support | .product | default |
| gblite | windows | preview | .product.gblite | gblite |
| everything-else | any | preview | - | - |

## Apps per tier

The supported set is listed below. Preview apps are excluded from that set. Hidden apps can have routes without appearing in the launcher.

### Desktop-local and cloud

`chat`, `drive`, `browser`, `jukebox`, `player`, `calculator`, `notes`, `notepad`, `photos`, `timer`, `weather`, `integrations`, `about`, `settings`, `docs`, `sheet`, `slides`, `paper`, `xrm`, `billing`, `products`, `tasks`, `calendar`, `mail`, `translation`, `clock`

### gblite

`chat`, `drive`, `about`, `settings`

See [product settings](../12-ecosystem-reference/product-branding.md) for the visibility fields and [Cargo feature profiles](../02-architecture-packages/cargo-features.md) for build options.

Source [botserver/.product.matrix](https://github.com/generalbots/generalbots/blob/main/botserver/.product.matrix).

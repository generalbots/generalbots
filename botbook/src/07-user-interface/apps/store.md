# App Store 🟡 PREVIEW

> **Preview application.** Usable today, not yet part of the supported surface.


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/store-screen.svg" alt="Store Interface Screen" width="960" height="600"></div></figure>

The App Store lists the applications available to this installation and lets you install, pin and manage what appears on your desktop.

## What it does

| Capability | Detail |
|---|---|
| **Browse** | Every application the backend offers, with name and description |
| **Search** | Find an app by name from the search box |
| **Preview** | Select an app to read its commands and requirements, and see whether it can actually open in this deployment |
| **Install / manage** | Add an application to your desktop or remove it from your own layout |
| **Popularity** | The backend keeps install counts so ranking survives navigation |

The preview is a preflight, not a promise. An app that the running build does not
compile, that needs a component this image does not install, or that has no launch
route is shown as **Can open: No** with the reason, and its **Preview** action stays
disabled. Previewing opens the app without installing it.
The launch route must resolve to this installation's own HTTP(S) origin; fragment,
external-host and non-web-protocol routes are not considered openable.
Category labels from the catalog are rendered as text in the filter controls.

## How this relates to the Preview switch

Two different gates control what you see, and it is worth knowing which is which:

| Gate | Who decides | Effect |
|---|---|---|
| **Preview mode** | The administrator, in the `.product` file | Hides unreleased applications from everyone until they turn Preview mode on |
| **App Store install** | You | Controls your own desktop layout, within what the installation makes available |

Installing from the store cannot reveal an application the product configuration has withheld — Preview mode decides that.

## Opening it

The App Store is a **preview** application. Turn on the **Preview** switch in the left sidebar, then open **App Store** from the app menu.

## See Also

- [Product configuration](../../12-ecosystem-reference/#preview_apps) - The `apps` and `preview_apps` lists
- [Desktop](./desktop.md) - The shell the store installs into
- [Apps overview](./) - Stability classification for the whole suite

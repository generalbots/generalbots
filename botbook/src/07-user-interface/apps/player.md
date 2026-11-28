# Player 🟡 PREVIEW - Media Viewer

<img src="../../assets/suite/player-flow.svg" alt="Player loading flow">

<img src="../../assets/suite/player-screen.svg" alt="Media Player screen">

<img src="../../assets/guides/desktop-map.svg" alt="Where Player appears in the General Bots desktop">

## What it is

Player is the media player for the suite (registry description for `player`).

## Open it

The registry lists `player` as always visible. Click **Start**, type **Player** and select its tile; see [Find an app](../../desktop/01-find-an-app.md).

## Do this

| Task | Label you will see |
|---|---|
| Find a file | **Search files...** |
| Browse the file list | **Files**, **Recent** |
| Narrow by type | **Filter videos**, **Filter audio**, **Filter documents**, **Filter images** |
| Play a file | **Play**, **Previous**, **Next** |
| Control sound and view | **Volume**, **Fullscreen** |
| Build a queue | **Add to playlist**, **Toggle playlist panel** |
| Take a file action | **Download**, **Share** |

1. Open **Media Player** and choose **Files** or **Recent**.
2. Use **Search files...** or a type filter to find the file.
3. Choose **Play**, then use **Previous** / **Next**, **Volume** or **Fullscreen**; **Add to playlist** queues another file.

## Limits

- **Service unavailable** is the app's own message when the backing service is not reachable.
- Loading is reported as **Loading...**; no editing controls are present in the player markup.

## Related

- [Drive](./drive.md) — file source used by the player
- [Storage API](../../08-rest-api-tools/storage-api.md) — file endpoints
- [Drive (configuration)](../../10-configuration-deployment/drive.md)

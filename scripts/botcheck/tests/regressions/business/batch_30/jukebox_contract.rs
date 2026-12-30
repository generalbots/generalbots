use super::common::{between, read_repo};
use regex::Regex;

#[test]
fn issue_3520_jukebox_contract() -> Result<(), String> {
    let html = read_repo("botui/ui/suite/jukebox/jukebox.html")?;
    let app = read_repo("botui/ui/suite/jukebox/jukebox.js")?;
    let helpers = read_repo("botui/ui/suite/jukebox/modules/01_helpers.js")?;
    let station = read_repo("botui/ui/suite/jukebox/modules/02_station.js")?;
    assert!(helpers.contains("window.GBSession.fetch(url, init)"));
    assert!(!helpers.contains("gb_access_token"));
    assert!(helpers.contains("active !== owner()"));
    assert!(helpers.contains("if (error?.permanent || attempt === 2)"));
    let playback = read_repo("botui/ui/suite/jukebox/modules/04_playback.js")?;
    let assistant = read_repo("botui/ui/suite/jukebox/modules/03_assistant.js")?;

    assert!(
        app.contains("highlighted: savedGenre")
            && app.contains("stationActive: false")
            && app.contains("current: null"),
        "the highlighted station is separate from the active/playing station"
    );
    assert!(
        helpers.contains("function nowPlayingText(current, playing, stopped, t)")
            && helpers.contains("\"NOW PLAYING\"")
            && helpers.contains("\"PAUSED\"")
            && helpers.contains("\"STOPPED\""),
        "Now playing distinguishes playing, paused and stopped"
    );
    assert!(
        app.contains("nowPlayingText(state.current") && app.contains("state.current.title"),
        "Now playing names the actual current track"
    );
    assert!(
        !app.contains("state.current = track") && playback.contains("state.current = track"),
        "Now playing changes only after a track is loaded"
    );
    assert!(
        html.contains("jukeboxPreview")
            && helpers.contains("function previewText(station, playing, active, t)")
            && helpers.contains("keeps playing until you tune"),
        "choosing a station previews it before switching"
    );

    assert!(
        station.contains("event.key === \"ArrowDown\" || event.key === \"ArrowUp\"")
            && station.contains("deps.highlightGenre(list[next].dataset.genre)"),
        "arrow keys only highlight a station"
    );
    assert!(
        station.contains("event.key === \"Enter\" || event.key === \" \"")
            && station.contains("selectOption(chosen)"),
        "Enter/Space explicitly tunes the highlighted station"
    );
    assert!(
        station.contains("deps.tuneButton.addEventListener")
            && station.contains("deps.activateGenre(state.highlighted)"),
        "the tune button activates the highlighted station"
    );

    assert!(
        html.contains("id=\"jukeboxPlay\"")
            && html.contains("id=\"jukeboxVolume\"")
            && html.contains("id=\"jukeboxVolumeDown\"")
            && html.contains("id=\"jukeboxVolumeUp\""),
        "play/pause and volume stay visible"
    );
    assert!(
        html.contains("id=\"jukeboxTrackTitle\"") && html.contains("id=\"jukeboxTrackStatus\""),
        "the current station and its status stay visible"
    );
    assert!(
        html.contains("id=\"jukeboxBuffer\"") && app.contains("function setBuffer"),
        "buffering has its own persistent status"
    );
    assert!(
        playback.contains("setBuffer(t(\"jukebox-buffering\", \"BUFFERING\")")
            && playback.contains("t(\"jukebox-loading-track\", \"LOADING\")"),
        "buffering and track loading are distinctly reported"
    );
    assert!(
        playback.contains("trackDetail(track)") && helpers.contains("function trackDetail(track)"),
        "real track metadata is shown when the engine reports it"
    );

    assert!(
        playback.contains("var token = state.token")
            && playback.contains("if (state.pending !== pending || token !== state.token) return")
            && playback.contains("if (token !== state.token) return"),
        "late responses from an older station request are ignored"
    );
    assert!(
        app.contains("token: 0") && playback.contains("state.token += 1"),
        "every tune advances the request token"
    );
    assert!(
        playback.contains("state.retryGenre = requestedGenre")
            && playback.contains("ENGINE UNAVAILABLE")
            && playback.contains("PRESS RETRY"),
        "a failed station offers retry without claiming a track"
    );
    assert!(
        !app.contains("state.current = track") && playback.contains("state.current = track"),
        "a failure does not replace Now playing"
    );
    assert!(
        playback.contains("function retryStation()")
            && playback.contains("state.retryGenre || state.highlighted || state.genre"),
        "retry resumes the failed/highlighted station deliberately"
    );
    assert!(html.contains("id=\"jukeboxRetry\""), "a visible retry control is offered");

    assert!(
        helpers.contains("VOLUME_KEY")
            && helpers.contains("function loadVolume()")
            && helpers.contains("function saveVolume(value)"),
        "volume is stored and restored"
    );
    assert!(
        app.contains("applyVolume(loadVolume(), false)"),
        "the stored volume is applied without starting playback"
    );
    assert!(
        helpers.contains("function loadGenre") && helpers.contains("function saveGenre"),
        "the selected station is stored and restored"
    );
    let autoplay = Regex::new(r"autoplay\s*=\s*true").map_err(|error| error.to_string())?;
    assert!(
        app.contains("stationActive: false") && !autoplay.is_match(&app),
        "reopening restores selection without forcing autoplay"
    );
    assert!(
        playback.contains("function stopStation()")
            && app.contains("stopStation: function ()")
            && html.contains("id=\"jukeboxStop\""),
        "Stop is an explicit control and stops playback"
    );

    assert!(
        html.contains("/suite/js/entity-chat.js") && html.contains("/suite/css/entity-chat.css"),
        "JukeBox uses the shared Assistant/Chat style"
    );
    assert!(
        assistant.contains("window.GBEntityChat.attach")
            && app.contains("\"Suggest a station for this activity\""),
        "the requested station question is offered"
    );
    assert!(
        helpers.contains("function chatContext(station, options, t)")
            && helpers.contains("Selected station: {station}. Supported stations: {stations}."),
        "the context carries only the selected genre and supported options"
    );
    assert!(
        app.contains("selectionContext()")
            && app.contains("chatContext(chosen.label, HELPERS.genreOptions(), t)"),
        "the context follows the highlighted station"
    );
    let chat_slice = between(&helpers, "function chatContext", "function previewText")?;
    let leak = Regex::new(r"(?i)localStorage|history|streamUrl|audio\.src|blob:")
        .map_err(|error| error.to_string())?;
    assert!(
        !leak.is_match(chat_slice),
        "listening history and stream addresses stay out of the Chat context"
    );
    let send = Regex::new(r"sendMessage\s*\(|\.send\s*\(").map_err(|error| error.to_string())?;
    assert!(
        assistant.contains("recheck: config.recheck") && !send.is_match(&assistant),
        "access is rechecked and nothing is sent automatically"
    );

    let combined = format!("{app}{playback}{station}");
    let blocking_alert =
        Regex::new(r"(^|[^.\w$])alert\s*\(").map_err(|error| error.to_string())?;
    assert!(
        !blocking_alert.is_match(&combined),
        "JukeBox uses inline status, not a blocking alert"
    );
    assert!(
        html.contains("type=\"button\"") && station.contains("addEventListener"),
        "station commands are real buttons, usable by touch"
    );
    assert!(
        app.contains("assistantHost") && html.contains("id=\"jukeboxAssistant\""),
        "the contextual Chat lives in a named host"
    );
    assert!(
        read_repo("botui/ui/suite/jukebox/jukebox.css")?.contains("@media"),
        "the player has narrow-window rules"
    );
    Ok(())
}

# Media player

Highlight a video or audio file, press Start, choose **Play**, then press A. Filepad plays it in the current window. Start shows or hides the controls.

## Controller controls

The bottom row contains **Play/Pause**, **Volume**, **Tracks**, **Fullscreen** and **Hide**. Move with Left/Right and activate with A. Up selects the seekbar; Left/Right then seek by ten seconds. Holding a direction repeats at the usual rate, with jumps that grow the longer it's held: 10 seconds at first, 30 after half a second, 60 after one second and 2 minutes from one and a half seconds on. A fresh press always jumps 10 seconds, so releasing or changing direction starts small again. Down returns to the buttons.

The controls disappear after three seconds without input, including while paused or in the volume menu. The Tracks picker stays visible until dismissed so long titles can be read. A direction reveals hidden controls without also activating or seeking. When hidden, A pauses and shows the controls. Resuming with hidden controls leaves them hidden. B hides all visible controls and menus, keeping playback and fullscreen unchanged. Press B again while the controls are hidden to close the player and return to the files.

The **Tracks** picker shows audio as music files and subtitles as text files, using the language and title supplied by the file. The groups start on separate grid rows, without a divider. Circular radio markers show the current audio and subtitle choices independently of controller focus. Navigate with the D-pad and press A to apply a choice. The picker stays open so both groups can be adjusted together. A marquee above the tiles shows the full focused track title, including text truncated in the tile captions. **Subtitles off** disables subtitles. Tracks discovered by mpv, including external subtitle tracks, appear here; there is no separate subtitle file picker.

**Sync subtitles**, the last tile in the Tracks picker, shifts the selected subtitles earlier or later. It's greyed out while subtitles are off. Opening it pauses playback and replaces the controls with a panel: a white line for the picture and sound, and a gold line for the subtitles, which overlap at 0.0 s and move apart as the delay changes. The view widens past ±5 s to keep the gold line in sight, up to mpv's ±60 s limit. With the lines focused, Left/Right moves the subtitles 0.1 s earlier or later, repeating while held; Down reaches −, the value, +, Reset and Done, where A on the value resets it too. B or Done closes the panel and resumes playback if it was playing. The delay is mpv's `sub-delay`, so it applies to the next line on screen and resets for each file.

Volume controls Filepad playback through mpv, from 0% to 100%. Up/Down changes it by five percentage points, and A toggles mute. The volume level is saved immediately and restored for the next file and after restarting Filepad. The menu shows **Player volume**. Use the device or desktop controls to change system volume.

A mouse can select buttons and tracks, drag or click the seekbar, and use the volume slider and mute button. Moving the pointer reveals the controls; a stationary pointer does not keep them visible.

## Audio-only files

Audio uses the same seekbar, playback, Player volume and track controls. When there is no selected video track, Filepad draws a colorful headphones icon. The shared control bar shows the filename and time while visible; when it hides, a centered filename, playback status and elapsed/total time appear beneath the icon. Files with an embedded video or cover image use mpv's video surface.

## Dimming and sleep

During loaded, unpaused playback, Filepad independently requests [screensaver/idle inhibition](https://specifications.freedesktop.org/idle-inhibit/0.1/index.html) through `org.freedesktop.ScreenSaver` and idle/suspend inhibition through the [desktop portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Inhibit.html). Pause, end-of-file, failure, closing the player and quitting Filepad release both requests. Replay/resume acquires them again. This applies equally to audio and video, windowed and fullscreen.

The audio clock updates four times per second during playback. Paused or ended audio has no periodic clock timer; input, UI animations and engine events can still request a redraw, as with video.

Calls run on a worker with three-second method timeouts; they never block controller input or rendering. The portal response also has a three-second deadline, including subscription and the initial call. Receiving a request handle alone is not treated as success: Filepad subscribes before calling and checks the matching `Request.Response` signal. Rejected, malformed and timed-out requests are released and their private connections closed. Closing during acquisition also releases any late result. If either service fails, the log (`~/.local/state/filepad/filepad.log`) records the failure and any successful inhibition remains active. Pause/resume retries both services. Filepad adds no native D-Bus library or helper-command dependency.

The direct screensaver request supports both `/org/freedesktop/ScreenSaver` and the legacy `/ScreenSaver` path. It stays independent because the GTK portal's screensaver fallback [rejects a combined suspend and idle request](https://github.com/flatpak/xdg-desktop-portal-gtk/issues/555), and some portal backends can [report success without actually inhibiting](https://github.com/flatpak/xdg-desktop-portal-gtk/issues/465).

This uses established desktop mechanisms: [VLC's D-Bus backend](https://github.com/videolan/vlc/blob/master/modules/misc/inhibit/dbus.c) and [Kodi's freedesktop backend](https://github.com/xbmc/xbmc/blob/master/xbmc/windowing/linux/OSScreenSaverFreedesktop.cpp) acquire and release screensaver cookies. [mpv's own window backends](https://mpv.io/manual/master/#options-stop-screensaver) use native X11 or Wayland inhibition; Filepad embeds mpv's renderer rather than those windows, so Filepad supplies the inhibition. The inhibition paths inspected in VLC, Kodi and mpv have no Steam Deck-specific branch. That does not establish hardware compatibility: [Kodi has also had a SteamOS Gaming Mode inhibition report](https://github.com/xbmc/xbmc/issues/27490).

Desktop/Steam policy decides whether to honor inhibition. Steam Deck Gaming Mode and real desktop dimming/suspend checks remain in [issue #5](https://github.com/ryanhossain9797/filepad/issues/5). There is no Gaming Mode special case.

For a quick SteamOS Gaming Mode check, open **Settings → Power**, shorten **Start screensaver after** for the active battery/plugged-in profile, and enable **Show screensavers when playing a game** under **Settings → Customization → Screensaver**. The screensaver's appearance is configured separately under **Settings → Customization**. First confirm the screensaver starts while Filepad is idle or paused, then play a movie without touching the controls for at least two timeout periods. Pause or close playback and confirm it starts again. Keep automatic suspend longer than the screensaver timeout for this test, restore your settings afterwards, and test battery and plugged-in profiles separately. [Steam's client strings](https://github.com/SteamDatabase/SteamTracking/blob/master/ClientExtracted/steamui/localization/steamui_english.json) identify the timeout, battery/AC profiles and in-game screensaver toggle; [Valve's October 13, 2026 notes](https://www.steamdeck.com/en/news?p=3&s=) describe video inhibition.

## Fullscreen and scaling

Choose **Fullscreen** to enter true desktop fullscreen and **Leave fullscreen** to return. Closing the player also leaves fullscreen, so the explorer remains a normal or maximized desktop window. The window manager restores the previous window state. In Gaming Mode, gamescope controls the presentation; Filepad has no separate Gaming Mode fullscreen policy.

Video renders at the viewport's physical resolution in both windowed and fullscreen playback. The saved display zoom changes the size of the controls, independently of the video surface. Compact controls keep all five actions available in a small window at 200% zoom.

The player never waits on mpv while drawing. It observes mpv's properties (video track, duration, pause, seekable, end of file, volume, mute and the track list) and keeps the latest values from mpv's events; only the playback time is read, once per frame, because mpv reports it about 20 times a second during audio-only playback and observing it would redraw that often. Celluloid and IINA read the time on a timer for the same reason. A video surface that can't be created or drawn ends playback with the reason in the top bar instead of leaving a black screen. mpv restores OpenGL's default state after drawing (`render_gl.h`), so Filepad only resets egui's state before handing the framebuffer to mpv.

## Validation fixtures

**tests/data/clip.mp4** is a generated silent H.264/AAC test pattern. **tracks.mkv** remuxes that fixture with two audio tracks and two authored subtitle tracks. Recreate it with FFmpeg:

    fixture_work=$(mktemp -d)
    printf '1\n00:00:00,000 --> 00:00:02,000\nHello Filepad\n' > "$fixture_work/english.srt"
    printf '1\n00:00:00,000 --> 00:00:02,000\nThai subtitle\n' > "$fixture_work/thai.srt"
    ffmpeg -v error -y -i tests/data/clip.mp4 \
      -i "$fixture_work/english.srt" -i "$fixture_work/thai.srt" \
      -map 0:v -map 0:a -map 0:a -map 1:s -map 2:s -c copy \
      -metadata:s:a:0 language=eng -metadata:s:a:0 title=Stereo \
      -metadata:s:a:1 language=jpn -metadata:s:a:1 title=Commentary \
      -metadata:s:s:0 language=eng -metadata:s:s:0 title=English \
      -metadata:s:s:1 language=tha -metadata:s:s:1 title=Thai \
      -disposition:a:0 default -disposition:a:1 0 \
      -disposition:s:0 default -disposition:s:1 0 tests/data/tracks.mkv
    rm -rf "$fixture_work"

**tone.flac** is a generated 20-second 440 Hz audio-only fixture. Recreate it with:

    ffmpeg -v error -f lavfi -i sine=frequency=440:sample_rate=22050:duration=20 -c:a flac tests/data/tone.flac

Headless scenarios route audio through an ALSA null device, independent of host sound servers. They do not establish audible output. The decoder tests check audio-only play/pause, seek, EOF and replay; the Weston scenario checks file-menu launch, exit/reopen, seek and Player volume. Private D-Bus tests exercise the portal request and release without touching the real desktop service. Test environments need dbus-daemon.

These fixtures verify decoding and track selection, not audible language differences. Real files, sound output and controller behavior on Steam Deck remain part of the release checklist.

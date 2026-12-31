# ytty

Browse and watch YouTube in the terminal: search, thumbnails, subscriptions,
history, a queue, and a built-in player that draws the video in the terminal
(with real pixels in terminals that support the kitty graphics protocol).

## Install

ytty needs [yt-dlp](https://github.com/yt-dlp/yt-dlp) at run time, and FFmpeg's
libraries to build.

```sh
# macOS
brew install ffmpeg pkgconf yt-dlp
# Debian / Ubuntu
sudo apt install libavformat-dev libavfilter-dev libavdevice-dev libswscale-dev libasound2-dev clang pkg-config yt-dlp

cargo install ytty
```

To play in a separate window instead (press `p`), install mpv or VLC.

## Use

```sh
ytty                      # search, your feed, saved videos, trending
ytty "lofi hip hop"       # start with a search
ytty --browser chrome     # use a browser's YouTube login: subscriptions, history
```

Press `?` for every key. The main ones:

| Key | |
| --- | --- |
| `j` `k` / arrows | Move |
| `/` | Search (end with `:playlists`, `:long`, `:hd`) |
| `Enter` | Play (the list plays on) / open |
| `e` `E` | Add to the queue: at the end / to play next |
| `p` | Switch player: terminal, mpv, VLC |
| `s` `S` | Save a video / follow a channel |
| `Space` `n` `N` | Pause, next / previous video |
| `,` `.` `-` `+` | Back / forward 10 s, volume |
| `v` | Pixels on / off |
| `D` `A` | Download the video (mp4) / just the sound (mp3) |
| `q` | Quit |

## License

MIT

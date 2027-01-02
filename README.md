# SnapClip

I got tired of using one app for screenshots, another for recording and another just to blur something. So I made one that does all of it.

Press a key, drag a box, done. It's copied and a little popup shows up in the corner. Click it if you want to draw on it, blur something, crop it or put a nice background behind it.

It records video too, with your PC's sound and your mic if you want. Nothing records until you hit Start. After that you can cut out the best part and turn it into a GIF that fits in Discord, or trim the ends off and save it as a shorter video.

Windows only. It works offline and nothing gets uploaded anywhere.

## Keys

| Keys | What it does |
| --- | --- |
| Ctrl+Shift+S | Snip an area |
| Ctrl+Shift+W | Snip a window |
| Ctrl+Shift+F | Snip the whole screen |
| Ctrl+Shift+G | Record a video |
| Ctrl+Shift+L | Capture something long by scrolling |
| Ctrl+Shift+O | Copy text off anything on your screen |
| Ctrl+Shift+C | Pick a color |

You can change these in Settings. You can also have it take over Win+Shift+S.

## Where stuff is

| Folder | What's in it |
| --- | --- |
| `app/src` | Everything you see: the editor, popups, player and settings |
| `app/src-tauri` | The part that takes the pictures, records and saves |
| `installer` | The setup program |

## Building it

It's made with Rust, Tauri and React. You need Node and Rust installed, then run `build.ps1`. The setup file ends up in the `build` folder.

## License

It's free. Use it, share it with your friends, whatever. Just don't sell it or say you made it. If you want to use my code in something, ask me first.

Made by @TheSaintCrowe

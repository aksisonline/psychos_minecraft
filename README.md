# psychos

One switch to connect to the psychos Minecraft server. No terminal, no `cloudflared`.

## Players

1. Download the file for your system from the latest release and open it
   (Windows: `psychos-windows-x64.exe`, Mac: `psychos-macos-*.zip`, Linux: `psychos-linux-x64`).
2. Flip the switch. It shows **Connected** and an address, normally `localhost:25565`.
3. In Minecraft, add a server with that address and join.
4. Keep the window open while you play. Switch it off or close it when you are done.

Windows may say "Windows protected your PC" (the app is not signed): choose **More info**, then **Run anyway**.
On a Mac, right-click the app, choose **Open**, then **Open** again.

## How it works

The server is reached through a Cloudflare Tunnel, which only carries web traffic to normal clients.
`cloudflared access tcp` works around that by wrapping the game's TCP stream in a WebSocket to the tunnel
hostname. This app does the same thing itself: it listens on `127.0.0.1` only, and for each connection from
Minecraft it opens `wss://psychos.aksisonline.com` and copies bytes both ways. When it is switched on it also
sends the Minecraft status request through the tunnel, to show whether the server is up.

## Command line

    psychos --ping                      # check the server and exit
    psychos --headless [--port 25565]   # run the relay without a window
    psychos --host other.example.com    # use a different tunnel hostname

## Build

    cargo build --release

Needs Rust only; there are no system libraries to install. Pushing a tag like `v0.1.0` builds Windows, macOS
(Apple silicon and Intel) and Linux files in GitHub Actions and attaches them to a release.

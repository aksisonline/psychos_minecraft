# psychos

**A simple tool to connect to the psychos Minecraft server.** One switch, no setup, no terminal.

The server isn't reachable by typing an address into Minecraft, so this small app does the connecting for you.
Turn it on, add `localhost` to your server list, and play.

## Download

Get the file for your system from the **[latest release](https://github.com/aksisonline/psychos_minecraft/releases/latest)**:

| System | File |
|---|---|
| Windows | `psychos-windows-x64.exe` |
| Mac (Apple silicon: M1, M2, M3 and newer) | `psychos-macos-arm64.zip` |
| Mac (Intel) | `psychos-macos-x64.zip` |
| Linux | `psychos-linux-x64` |

## How to play

1. Open the app and flip the switch. It turns green and says **Connected**.
2. In Minecraft, go to **Multiplayer → Add Server** and enter the address the app shows, normally
   `localhost:25565` (there is a **Copy** button).
3. Join the server.
4. **Keep the app open while you play.** Switch it off or close it when you are done.

You only add the server to Minecraft once. After that, just flip the switch and join.

The server runs Minecraft **26.4** in offline mode, so cracked launchers work too.

### First-run warnings

The app isn't code-signed (that costs money), so your system may be cautious the first time:

- **Windows:** "Windows protected your PC". Click **More info**, then **Run anyway**.
- **Mac:** unzip it and open `psychos.app`. macOS will say it can't verify the app, because it isn't notarized
  (that needs a paid Apple account). Open **System Settings → Privacy & Security**, scroll down, and click
  **Open Anyway** next to "psychos". If macOS says the app is **"damaged"**, it isn't. Run this once in Terminal,
  then open the app again:

      xattr -cr ~/Downloads/psychos.app

- **Linux:** make it runnable once with `chmod +x psychos-linux-x64`, then run it.

## Troubleshooting

| What you see | What it means |
|---|---|
| "Server did not answer… It may be offline." | The tunnel is up but the server isn't answering. Try again in a minute, or ask the host. |
| "Port 25565 is already in use" | Another program is using that port. The app tries the next ports automatically and shows the address it picked, so use that one. |
| Minecraft says "Can't connect to server" | Check the app is switched on and shows **Connected**, and that the address in Minecraft matches the one in the app. |
| Mac says the app is "damaged" | It is not damaged, just unverified. Run `xattr -cr ~/Downloads/psychos.app` in Terminal (see above). |
| Antivirus complains | It's a new, unsigned program. The full source is in this repository if you want to check it or build it yourself. |

## How it works

The server sits behind a [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/),
which hides the host's home network from the internet. That tunnel carries web traffic to normal programs, not raw
Minecraft connections. The usual workaround is Cloudflare's `cloudflared access tcp` command, which wraps the game's
connection in a WebSocket.

This app does the same thing by itself, in one small file:

1. It listens on **`127.0.0.1` only**, so nothing else on your network can use it.
2. For each connection Minecraft makes, it opens a secure WebSocket (`wss://`) to the tunnel hostname and copies the
   bytes both ways.
3. When switched on, it also sends a Minecraft status request through the tunnel to show whether the server is up.

It talks to one hostname, `psychos.aksisonline.com`, collects nothing and has no accounts or telemetry.

## Command line

    psychos --ping                       check the server and exit
    psychos --headless [--port 25565]    run the relay without a window
    psychos --host other.example.com     use a different tunnel hostname

## Build it yourself

You only need [Rust](https://rustup.rs/); there are no system libraries to install.

    git clone https://github.com/aksisonline/psychos_minecraft
    cd psychos_minecraft
    cargo build --release

The program is in `target/release/`. Pushing a tag such as `v0.1.0` builds Windows, macOS (Apple silicon and Intel)
and Linux files in GitHub Actions and attaches them to a release.

## License

[MIT](LICENSE). This is an unofficial fan project and is not affiliated with Mojang or Microsoft.

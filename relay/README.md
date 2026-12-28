# The relay

A small server for play over the internet: it brings two players together and passes their messages on, and it keeps StreetPass
messages for other players. Players only connect outwards, so nobody has to open a port. It holds nothing of the game.

It never tells a player another player's address. What it keeps on disk: the newest StreetPass message of each player
(1032 bytes: the hero's name, look, team and level), under a mark that says nothing about who it is.

## Run it
```
cargo build --release
target/release/fusions-relay --data D:/relay_data
```
| Option | What |
|---|---|
| `--listen 127.0.0.1:24874` | where it takes connections. Leave it on 127.0.0.1 behind a tunnel: nothing is open to the network then |
| `--data <folder>` | the StreetPass messages, `relay_data` beside the program unless told otherwise |
| `--proxy <network>` | where a proxy in front of it connects from, like `172.16.0.0/12`: it's believed when it says who a player is |
| `--delay <ms>` | tests only: everything to players waits this long |

## In a container
This is how the players' relay runs: on an Unraid server, behind Caddy, behind Cloudflare. `docker build -t fusions-relay .` in this folder
builds it and runs the tests; the image has 9 MB, runs as nobody:users (99:100) and writes only to `/data`.
```
docker run -d --name fusions-relay --init --read-only --cap-drop=ALL -p 24874:24874 -v <folder>:/data fusions-relay --proxy 172.16.0.0/12
```
* `<folder>` has to belong to 99:100.
* `--proxy` names the network the proxy in front connects from, here Docker's own. Without it all players count as one address, and the
  seventh match is turned away (12 connections an address).
* Unraid: `unraid/my-fusions-relay.xml` goes into `/boot/config/plugins/dockerMan/templates-user/`, then Docker > Add Container > the
  template. Turn Autostart on.
* Caddy: `unraid/caddy.txt` goes into the block of the domain (`*.example.com`), with your own host name. It takes the players' addresses
  only from Cloudflare, whose networks it lists, and lets matches go on for an hour when Caddy reads a changed config.
* The router needs no port for the relay itself, only the proxy's 443.

A new version: build again, then in Unraid click the container > Edit > Apply (it is made anew from the image; the messages stay).
Matches that are running end.

## Behind a domain with Cloudflare Tunnel
Without a proxy or an open port: the tunnel's program connects outwards too, so the router stays as it is. The domain has to be on
Cloudflare. Written from Cloudflare's documentation, not run by us.

1. Install `cloudflared`, then `cloudflared tunnel login` and `cloudflared tunnel create fusions`.
2. `cloudflared tunnel route dns fusions relay.<your domain>`
3. In `%USERPROFILE%/.cloudflared/config.yml`:
   ```
   tunnel: <the id from step 1>
   credentials-file: <the .json file step 1 named>
   ingress:
     - hostname: relay.<your domain>
       service: http://127.0.0.1:24874
     - service: http_status:404
   ```
4. Start the relay and `cloudflared tunnel run fusions`. `https://relay.<your domain>` in a browser says "The relay is running."

## The address
`RELAY` in `runtime/online.rs` is the address the program uses, `wss://sloppy.foosty.net`. A player can enter another one in the game's
window under Multiplayer. **Tests must name their own** (`relay_address` in their settings), or they meet real players.

## Measure the delay
Zakuro's example `online_probe` (`runtime/online_probe.rs`) sends messages through a relay and back. On 127.0.0.1 the relay itself takes
0.16 ms (95 % under 0.21, 1200 messages, none lost), so the delay is that of the way to the server and back out. Battles between two
copies ran in step with 0, 5 and 15 ms added. Over the domain, with both players and the server in one
house: 23.5 ms from player to player (95 % under 29, 600 messages, none lost). Players further away add their own way to Cloudflare.

## When players run other versions
`RELAY_VERSION` and `ROOM_VERSION` in `src/wire.rs` say who understands whom; the port uses the same file. Raise the relay's only when old
programs can't talk to it any more. Players are only matched with their own game.

`cargo test` checks matching, limits, broken messages and what is kept.

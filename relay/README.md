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
docker network create --subnet 172.30.24.0/29 --gateway 172.30.24.1 fusions
docker run -d --name fusions-relay --network fusions --init --read-only --cap-drop=ALL -p 24874:24874 -v <folder>:/data fusions-relay --proxy 172.30.24.1
```
* A network of its own: the relay is open to strangers and has nothing to do with the server's other containers.
* `<folder>` has to belong to 99:100.
* `--proxy` names the network the proxy in front connects from, here the gateway of the relay's network, which is what a proxy that goes over the server's own address looks like. Without it all players count as one address, and the
  seventh match is turned away (12 connections an address).
* Unraid: `unraid/my-fusions-relay.xml` goes into `/boot/config/plugins/dockerMan/templates-user/`, then Docker > Add Container > the
  template. Turn Autostart on. The network `fusions` has to be there first (above).
* Caddy: `unraid/caddy.txt` goes into the block of the domain (`*.example.com`), with your own host name. It takes the players' addresses
  only from Cloudflare, whose networks it lists, and lets matches go on for an hour when Caddy reads a changed config.
* The router needs no port for the relay itself, only the proxy's 443.

A new version: build again, then in Unraid click the container > Edit > Apply (it is made anew from the image; the messages stay).
Matches that are running end.

## Limits
For all of them the numbers and reasons are at the top of `src/main.rs` and `src/passes.rs`.
* 500 connections, 12 from one address. An IPv6 network (/64) counts as one address, and a larger one (/48) as five.
* A request has to be complete within 10 seconds, and at most 200 are unfinished at a time. After it a player has 20 seconds to say what they want.
* 200 KB/s from each player. Somebody who doesn't take what waits for them is let go when it's 512 KB.
* StreetPass messages: only for the six versions of the game, 5000 players each, 32 MB together, and 20 new players a day from one address. The
  oldest message goes first.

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

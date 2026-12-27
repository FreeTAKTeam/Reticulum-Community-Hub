# Live video with MediaMTX

RCH can control a [MediaMTX](https://mediamtx.org) server: MediaMTX carries the video over IP, and RCH decides which streams exist, who may send one and which are live. Video is off until you configure a server, and nothing else in RCH depends on it.

This is the server side of [#341](https://github.com/FreeTAKTeam/Reticulum-Community-Hub/issues/341). RCH tells the team over LXMF when a stream starts or ends. The web page plays the live ones together on a video wall.

The parts that other apps can use, such as the MediaMTX client and the [announcement format](https://github.com/FreeTAKTeam/R3AKT/blob/main/docs/architecture/r3v-video.md), are in the `r3akt-video` crate in the [R3AKT repo](https://github.com/FreeTAKTeam/R3AKT). The root `Cargo.toml` pins its commit.

## How the two work together

- RCH creates and removes the MediaMTX paths through the control API. It owns only the paths named `r3v-…` and leaves all others alone.
- MediaMTX asks RCH about every publish, read and API call. RCH answers from its keys, never from the caller's address, so the answer is the same wherever MediaMTX runs.
- RCH looks at MediaMTX every 3 seconds. A stream has started when its path can be read, and has ended after 10 seconds without it. If MediaMTX does not answer, RCH changes nothing.
- RCH's own list is the only one that counts. After a restart of either program, RCH adds the missing paths again.

RCH uses the MediaMTX v3 API and its field names from v1.23.0. What RCH changes there lives in the memory of MediaMTX only: a restart, or an edit of `mediamtx.yml`, forgets it. That is why RCH compares every 3 seconds and never relies on what MediaMTX kept.

## MediaMTX on the hub's machine

`mediamtx.yml`:

```yaml
authMethod: http
authHTTPAddress: http://127.0.0.1:8000/internal/video/access

api: yes
apiAddress: 127.0.0.1:9997

# Publishers use RTMP on port 1935. Viewers will use WebRTC.
rtmp: yes
webrtc: yes
srt: no
hls: no
rtsp: no
moq: no

paths: {}
```

Then enter the addresses in the web page under **Files > Video control** and press **Test**, then **Save**. They work at once, without a restart, and go to the `[video]` section of `config.ini`. You can also set them there or in the environment, before RCH starts. An environment variable wins, and the page then shows the address without letting you change it:

| Environment | `[video]` | Value |
|---|---|---|
| `RCH_VIDEO_API_URL` | `api_url` | `http://127.0.0.1:9997` |
| `RCH_VIDEO_WEBRTC_URL` | `webrtc_url` | `http://127.0.0.1:8889`. Without it, nobody can watch through RCH |
| `RCH_VIDEO_PUBLISH_URL` | `publish_url` | Optional: the address that publishers reach, such as `rtmp://video.example.org:1935` |

## MediaMTX on another machine

Three settings change, and both directions need HTTPS:

- `RCH_VIDEO_API_URL` and `RCH_VIDEO_WEBRTC_URL` are `https` addresses. RCH refuses plain `http` to another machine.
- `authHTTPAddress` is the `https` address of RCH followed by `/internal/video/access`.

Let only the hub reach the control API, with a firewall rule or a reverse proxy. Do this even though RCH checks API calls: whether MediaMTX asks for them depends on its version and configuration, and an open control API can change everything on that server.

## Streams

All calls need the usual RCH credential.

- `POST /Video/Streams` with `{"name": "Drone 1", "teamUid": "…", "objectId": "…", "device": "drone", "operatorUid": "…"}` registers a stream. The name has 1 to 24 bytes, and `objectId`, the map object it belongs to, is optional. So are `device` (`drone`, `binox`, `nightVision` or `camera`) and `operatorUid` (a team member); the video wall shows both, and the message to the team does not carry them. The answer holds the publish path, user, key and, with `publish_url` set, the complete RTMP address for the drone app. **The key is shown only in this answer.** If it is lost, remove the stream and register it again.
- `GET /Video/Streams` lists the streams, whether each is live, and whether RCH can use the server. `fromPhone` marks those that a phone asked for.
- `DELETE /Video/Streams/{stream_id}` removes a stream. RCH refuses its key from then on and removes the path.

A hub holds at most 32 streams. Starts, ends and server problems are in the event log.

## Controlling the videos

**Files > Video control** shows how many videos are live, how many people watch, how much arrives, and whether the server works. Each video has its state, picture size, codec, bitrate and viewers. A viewer is one open playback, so one open wall counts once for each video.

- **Stop** ends a video at once: RCH takes its path from MediaMTX, which cuts off the device, and refuses the key from then on. The team hears that the video ended. Stopping one video does not touch the others.
- **Start** lets the device in again. RCH can't make a drone, binoculars or a phone send. The picture comes back when the device sends, by itself if its app keeps trying.
- **Add** registers a video and shows its address and key once. **Remove** ends it for good.
- **Recording** is marked when MediaMTX records the video. RCH does not turn that on or off.
- **Another server:** saving a new API address ends the live videos, because RCH takes its paths from the previous server. The devices then need the new publish address.

The same over the API, with the usual RCH credential:

- `POST /Video/Streams/{stream_id}/Stop` and `POST /Video/Streams/{stream_id}/Start`.
- `GET /Video/Streams` has `stopped` for each stream, and `media` with the figures for a live one. `bitrate` is in bits per second, and null until the second look.
- `GET /Video/Server` and `PUT /Video/Server` read and save the addresses, as `apiUrl`, `webrtcUrl` and `publishUrl`.
- `POST /Video/Server/Test` tries addresses without saving them and lists what is wrong: no answer, a MediaMTX that does not ask this hub for access, or RTMP or WebRTC turned off.

## The video wall

**Files > Videos** in the web page plays every live stream at once, for example three drones, two binoculars and a night vision device. A bar below each picture names it, its device, operator and team, and says in a word whether it is live. It never covers the picture, because binoculars and night vision draw their own data there. Where there is room, as with a single or a maximized video, the bar adds the start time, size, frame rate and bitrate.

- **Starts and ends:** the page asks RCH every 3 seconds. A new video appears by itself, and an ended one leaves; the others play on.
- **Trouble:** a picture that stands still for 4 seconds is marked as frozen. After 6 seconds the page connects again, and it keeps trying. Only a video with a problem gets an orange or red edge.
- **Layout:** the wall gives one to nine videos the largest equal size that fits the window, with the list of streams that are not sending still in view. Two videos stand side by side where a stack would be hardly larger. From the tenth on there is a second page, and only the page on screen is fetched and decoded.
- **One video:** **Maximize**, or a double click on the picture, gives it the whole wall. **Back to all** or Escape returns. The others stay connected meanwhile, so they are back at once. When the maximized video ends, the wall returns by itself.
- **Out of sight:** 30 seconds after the browser tab is hidden, all playback ends. It returns with the tab.
- **Sound:** none.

**Bandwidth:** MediaMTX does not convert video. It receives the sum of all bitrates, and sends that sum again for each open wall. Measured with MediaMTX 1.23.0 and one wall, H.264 at 30 frames per second, on one core of a small cloud server:

| Videos | 960 x 540 at 0.8 Mbit/s | 1280 x 720 at 2 Mbit/s | MediaMTX processor | MediaMTX memory |
|---|---|---|---|---|
| 1 | 0.8 Mbit/s | 2.1 Mbit/s | 1 to 2% | 56 MB |
| 3 | 2.5 Mbit/s | 6.3 Mbit/s | 3 to 4% | 64 MB |
| 5 | 4.2 Mbit/s | 10.5 Mbit/s | 5 to 6% | 73 MB |
| 9 | 7.5 Mbit/s | 18.8 Mbit/s | 8 to 11% | 91 MB |

RCH itself stays below 2% and 50 MB, however many videos play.

## Watching over the API

`POST /Video/Streams/{stream_id}/Playback` with `{"offer": "…"}` takes a WebRTC offer that holds all of its ICE candidates. The answer is `{"session": "…", "answer": "…"}`. `DELETE /Video/Streams/{stream_id}/Playback/{session}` ends it, and so does closing the connection.

RCH only passes on the offer and the answer. The video goes straight from MediaMTX to the viewer, encrypted, and never through RCH. So the viewer's network must reach MediaMTX:

- **Port:** 8189 over UDP by default (`webrtcLocalUDPAddress`). On a network that blocks UDP, set `webrtcLocalTCPAddress: :8189` as well.
- **Address:** MediaMTX offers the addresses of its own network interfaces. Behind NAT or in a container, add the address that viewers reach to `webrtcAdditionalHosts`.
- **Codec:** H.264 without B-frames plays in every current browser. MediaMTX can't send B-frames over WebRTC, and few browsers play H.265.

## What the team receives

When a stream starts, RCH sends one LXMF message to each REM phone in the stream's team, also to phones that are offline. When it ends, or you remove it while it is live, RCH sends one more. The message says which stream it is, since when it runs and its name, never an address or a key. Nothing else is sent: no repeats and no reminders.

- Phones that paused the hub's messages or take text only are left out, as for map markers. Other LXMF apps get nothing, because they can't show it.
- RCH saves the new state and its messages together, so a crash neither loses an announcement nor sends it twice.
- An announcement that still waits in the hub is dropped when a newer one replaces it. RCH can't call back a message that Reticulum already has. A phone sorts that out itself: it ignores older revisions, and a start is valid for 30 minutes.

## What a phone can ask for

A REM phone sends these commands over LXMF. RCH answers only that phone. It can see and watch the live videos of its own team. A video of another team gets the same answer as one that does not exist.

- **`mission.video.list`**, no arguments: up to 8 live videos, newest first, and `total`. Each has its `stream_id`, `revision`, `started_at`, `valid_for_minutes` and `name`, and `object_id` if it is linked to an object.
- **`mission.video.play`** with `stream_id` and `offer`: the same WebRTC offer as over the API. The result holds MediaMTX's `answer`. The video itself never goes over LXMF, so the phone needs an IP connection to MediaMTX. Measured over a direct link: 2.2 KB for the offer's message and 1.5 KB for the answer's.

- **`mission.video.publish`** with `name`, `team_uid` and, as over the API, `device` (`camera` without it) and `object_id`: a stream of the phone's own. The result holds `stream_id` and `url`, the complete RTMP address with its key, and only this phone gets it. RCH needs a publish address for that. The path is there within 3 seconds, so an app that is refused at first tries again.
- **`mission.video.unpublish`** with `stream_id`: ends a stream of the phone's own and withdraws its key. The team hears that the video ended.

A refusal has one of these codes: `video_off`, `invalid_payload`, `not_live`, `busy`, `playback_off`, `unplayable`, `video_unavailable`, `publish_off`, `not_in_team`, `unauthorized`, `stopped`, `full`, `not_found`.

## Who may start a video from a phone

Everyone in a team, without a key or an address to enter: the app asks with `mission.video.publish` and gets its own. It does not depend on **Authorization Required**.

To keep someone out, revoke it under **Files > Video control > Videos from REM**, for a person with all their devices or for one device. **Users** has it too, in the rights matrix with the scope **Global**. Over the API it is the operation right `mission.video.publish`: `DELETE /api/r3akt/rights/grants` revokes and `PUT` allows again, with `subject_type` `team_member` and the member's `subject_id`, or `identity` and the device's identity. A denial for either is enough.

- **Revoking**, banning the phone or taking the person out of the team ends their videos within 3 seconds and withdraws the keys.
- **One stream for each device:** a phone that asks again while its video is live gets the same address, because the first answer can be lost. Otherwise it gets a new one, and the old key is refused.
- **Limits:** at most 9 streams of phones at a time, within the 32 that a hub holds.
- **Unused:** RCH keeps a phone's stream for 10 minutes while nothing arrives, so a phone that lost its network can go on. Then the stream and its key are gone.
- **Stop** also holds for the phone: it can't start that device's video anew until an operator starts or removes it. After **Remove** it can.

RTMP sends the key and the video unencrypted. Over a network that you do not trust, use RTMPS or a VPN between the publisher and MediaMTX.

## Not covered

- RCH never sets `record`, so the MediaMTX default applies: no recording.
- RCH does not make MediaMTX fetch a video, for example from an RTSP camera. Devices send to MediaMTX.
- RCH does not install, start or update MediaMTX.

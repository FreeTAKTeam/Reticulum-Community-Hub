import { expect, test, type Page } from "@playwright/test";

// The page plays the video server too: a second WebRTC peer sends a drawn picture.
// Its addresses must stay readable, because no mDNS responder runs in CI.
test.use({
  launchOptions: { args: ["--disable-features=WebRtcHideLocalIpsWithMdns"] },
  viewport: { width: 1600, height: 1000 }
});

type Scene = "drone" | "binox" | "nightVision";
const scenes: [string, Scene, string, string][] = [
  ["Drone 1", "drone", "Ana", "YELLOW"],
  ["Drone 2", "drone", "Marc", "RED"],
  ["Binox north", "binox", "Lena", "YELLOW"],
  ["Binox ridge", "binox", "Tom", "DARK_BLUE"],
  ["Night watch 1", "nightVision", "Sofia", "RED"],
  ["Night watch 2", "nightVision", "Paul", "DARK_BLUE"]
];

const send = (page: Page, session: string, scene: Scene, offer: string): Promise<string> =>
  page.evaluate(async ({ session, scene, offer }) => {
    const canvas = document.createElement("canvas");
    canvas.width = 640; canvas.height = 360;
    const context = canvas.getContext("2d");
    if (!context) { throw new Error("No canvas"); }
    const [far, near, mark] = {
      drone: ["#7d9a62", "#4d6b3c", "#e8e2cf"], binox: ["#20242c", "#4a505c", "#fff3d6"], nightVision: ["#04260d", "#0c5a22", "#a9ffb8"]
    }[scene];
    let step = Number(session.split("-")[1]) * 157;
    const draw = () => {
      step += 1;
      context.fillStyle = far; context.fillRect(0, 0, 640, 360);
      context.fillStyle = near;
      for (let hill = 0; hill < 7; hill += 1) {
        context.beginPath();
        context.ellipse(((hill * 130 + step) % 900) - 120, 330 - hill % 3 * 45, 120, 60 + hill * 6, 0, 0, Math.PI * 2);
        context.fill();
      }
      context.fillStyle = mark; context.fillRect(300 + Math.sin(step / 20) * 80, 205, 14, 30);
      context.strokeStyle = mark; context.strokeRect(270, 150, 100, 100);
    };
    draw();
    const timer = window.setInterval(draw, 66);
    const peer = new RTCPeerConnection();
    const stream = canvas.captureStream(15);
    stream.getTracks().forEach((track) => peer.addTrack(track, stream));
    await peer.setRemoteDescription({ type: "offer", sdp: offer });
    await peer.setLocalDescription(await peer.createAnswer());
    if (peer.iceGatheringState !== "complete") {
      await new Promise<void>((resolve) => {
        peer.addEventListener("icegatheringstatechange", () => { if (peer.iceGatheringState === "complete") { resolve(); } });
      });
    }
    const senders = (Reflect.get(window, "senders") ?? new Map()) as Map<string, () => void>;
    senders.set(session, () => { window.clearInterval(timer); peer.close(); });
    Reflect.set(window, "senders", senders);
    return peer.localDescription?.sdp ?? "";
  }, { session, scene, offer });

test("the video wall plays six videos at once and follows starts and ends", async ({ page }, info) => {
  const live = new Set(scenes.slice(0, 5).map(([name]) => name));
  const ended: string[] = [];
  let sessions = 0;
  await page.route("**/*", async (route) => {
    const url = new URL(route.request().url());
    const [, area, , id, action, session] = url.pathname.split("/");
    if (url.pathname === "/api/v1/app/info") { await route.fulfill({ json: { name: "Video fixture", version: "test" } }); }
    else if (url.pathname === "/api/r3akt/setup/status") { await route.fulfill({ json: { setup_required: false } }); }
    else if (url.pathname === "/Status") { await route.fulfill({ json: { status: "ok" } }); }
    else if (url.pathname === "/File" || url.pathname === "/Image") { await route.fulfill({ json: [] }); }
    else if (area === "Video" && action === "Playback" && route.request().method() === "POST") {
      const scene = scenes[Number(id)];
      const name = `session-${sessions += 1}`;
      const { offer } = route.request().postDataJSON() as { offer: string };
      await route.fulfill({ status: 201, json: { session: name, answer: await send(page, name, scene[1], offer) } });
    } else if (area === "Video" && action === "Playback") {
      ended.push(session);
      await route.fulfill({ status: 204 });
    } else if (area === "Video") {
      await route.fulfill({ json: {
        enabled: true, playback: true, server: { reachable: true },
        items: scenes.map(([name, device, operatorName, teamColor], index) => ({
          streamId: String(index), name, device, operatorName, teamColor, live: live.has(name), startedAt: 1798081951
        }))
      } });
    } else { await route.fallback(); }
  });

  await page.goto("/files");
  await page.getByRole("combobox", { name: "Auth Mode" }).selectOption("none");
  await page.getByRole("button", { name: "Log in", exact: true }).click();
  await expect(page).toHaveURL(/\/files$/);
  await page.getByRole("button", { name: "Videos", exact: true }).first().click();

  const wall = page.getByRole("region", { name: "Video wall" });
  const tiles = wall.getByRole("article");
  const playing = () => wall.locator("video").evaluateAll((videos) =>
    videos.filter((video) => (video as HTMLVideoElement).videoWidth > 0 && (video as HTMLVideoElement).currentTime > 0).length);
  await expect(tiles).toHaveCount(5);
  await expect(wall.getByText("Not sending now")).toBeVisible();
  await expect.poll(playing, { timeout: 20000 }).toBe(5);

  live.add("Night watch 2");
  await expect(tiles).toHaveCount(6);
  await expect.poll(playing, { timeout: 20000 }).toBe(6);
  await expect(wall.getByText("Live", { exact: true })).toHaveCount(6, { timeout: 20000 });
  await expect(wall.getByText(/fps/)).toHaveCount(6, { timeout: 20000 });
  await page.screenshot({ path: info.outputPath("video-wall.png"), fullPage: true });

  // An ended video leaves; the others play on over the same connections.
  const before = sessions;
  live.delete("Drone 2");
  await expect(tiles).toHaveCount(5);
  await expect.poll(() => ended.length).toBe(1);
  await expect.poll(playing).toBe(5);
  expect(sessions).toBe(before);

  await tiles.first().getByRole("button", { name: "Enlarge" }).click();
  await expect(tiles.first().getByRole("button", { name: "Shrink" })).toBeVisible();
  await page.screenshot({ path: info.outputPath("video-wall-enlarged.png"), fullPage: true });

  // Leaving the wall ends every playback.
  await page.getByRole("button", { name: "Images", exact: true }).first().click();
  await expect.poll(() => ended.length).toBe(sessions);
});

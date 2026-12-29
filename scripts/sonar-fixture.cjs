const fs = require("node:fs");
const http = require("node:http");
const https = require("node:https");

const devices = ["Headset", "Speakers", "Mic", "USB Mic"].map((friendlyName, i) => ({
  friendlyName, id: "d" + i, dataFlow: i >= 2 ? "capture" : "render",
  role: "none", state: "active", isVad: false,
}));
const routes = ["monitoring", "streaming", "mic"].map((streamRedirectionId, i) => ({
  streamRedirectionId, deviceId: "d" + i, isRunning: true,
}));
const channels = ["master", "game", "chatRender", "media", "aux", "chatCapture"];
const levels = Object.fromEntries(channels.map((name, i) => [name, { stream: {
  monitoring: { volume: [0.6, 0.72, 0.54, 0.45, 0.25, 0.65][i], muted: false },
  streaming: { volume: [0.8, 0.55, 0.7, 0.4, 0.15, 0.9][i], muted: i === 4 },
} }]));
const { master, ...inputs } = levels;
const classicRoutes = ["game", "chat", "media", "aux", "mic"].map(id => ({
  id, deviceId: id === "mic" ? "d2" : "d0", isRunning: true,
}));
const classicLevels = Object.fromEntries(channels.map(name => [name, {
  classic: { volume: name === "master" ? 0.42 : 0.7, muted: false },
}]));
const { master: classicMaster, ...classicInputs } = classicLevels;
const replies = {
  "/classicRedirections": classicRoutes,
  "/volumeSettings/classic": { masters: classicMaster, devices: classicInputs },
  "/mode": "stream",
  "/audioDevices": devices,
  "/streamRedirections": routes,
  "/volumeSettings/streamer": { masters: master, devices: inputs },
};
const sonar = http.createServer((req, res) => {
  if (req.method === "GET" && Object.hasOwn(replies, req.url)) {
    res.end(JSON.stringify(replies[req.url]));
    return;
  }
  if (req.method === "PUT") {
    const classic = replies["/mode"] === "classic";
    const mode = /^\/mode\/(stream|classic)$/.exec(req.url);
    const level = classic
      ? /^\/volumeSettings\/classic\/(Master|game|chatRender|chatCapture|media|aux)\/(Mute|Volume)\/([^/]+)$/.exec(req.url)
      : /^\/volumeSettings\/streamer\/(monitoring|streaming)\/(\w+)\/(isMuted|volume)\/([^/]+)$/.exec(req.url);
    const route = classic
      ? /^\/classicRedirections\/(game|chat|media|aux|mic|render)\/deviceId\/(d\d+)$/.exec(req.url)
      : /^\/streamRedirections\/(monitoring|streaming|mic)\/deviceId\/(d\d+)$/.exec(req.url);
    if (mode) {
      replies["/mode"] = mode[1];
    } else if (level) {
      const channel = classic ? (level[1] === "Master" ? "master" : level[1]) : level[2];
      if (!channels.includes(channel)) { res.writeHead(400).end(); return; }
      const mix = classic ? classicLevels[channel].classic : levels[channel].stream[level[1]];
      const [action, value] = level.slice(-2);
      if (["isMuted", "Mute"].includes(action) && ["true", "false"].includes(value)) {
        mix.muted = value === "true";
      } else if (action.toLowerCase() === "volume" && Number(value) >= 0 && Number(value) <= 1) {
        mix.volume = Number(value);
      } else {
        res.writeHead(400).end();
        return;
      }
    } else if (route && devices.some(d => d.id === route[2] && (d.dataFlow === "capture") === (route[1] === "mic"))) {
      if (classic) {
        for (const output of classicRoutes) {
          if (route[1] === output.id || (route[1] === "render" && output.id !== "mic")) output.deviceId = route[2];
        }
      } else {
        routes.find(r => r.streamRedirectionId === route[1]).deviceId = route[2];
      }
    } else {
      res.writeHead(400).end();
      return;
    }
    fs.appendFileSync("requests.txt", req.url + "\n");
    res.writeHead(204).end();
    return;
  }
  res.writeHead(404).end();
});

sonar.listen(0, "127.0.0.1", () => {
  const metadata = { webServerAddress: "http://127.0.0.1:" + sonar.address().port };
  const tls = { key: fs.readFileSync("key.pem"), cert: fs.readFileSync("cert.pem") };
  const gg = https.createServer(tls, (req, res) => {
    if (req.url !== "/subApps") return res.writeHead(404).end();
    res.end(JSON.stringify({ subApps: { sonar: {
      isEnabled: true, isReady: true, isRunning: true, metadata,
    } } }));
  });
  gg.listen(0, "127.0.0.1", () => {
    fs.mkdirSync("SteelSeries/GG", { recursive: true });
    fs.writeFileSync("SteelSeries/GG/coreProps.tmp", JSON.stringify({
      ggEncryptedAddress: "127.0.0.1:" + gg.address().port,
    }));
    fs.renameSync("SteelSeries/GG/coreProps.tmp", "SteelSeries/GG/coreProps.json");
  });
});

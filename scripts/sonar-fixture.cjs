const fs = require("node:fs");
const http = require("node:http");
const https = require("node:https");

const devices = ["Headset", "Speakers", "Mic"].map((friendlyName, i) => ({
  friendlyName, id: "d" + i, dataFlow: i === 2 ? "capture" : "render",
  role: "none", state: "active", isVad: false,
}));
const routes = ["monitoring", "streaming", "mic"].map((streamRedirectionId, i) => ({
  streamRedirectionId, deviceId: "d" + i, isRunning: true,
}));
const stream = {
  monitoring: { volume: 0.6, muted: false },
  streaming: { volume: 0.8, muted: false },
};
const replies = {
  "/mode": "stream",
  "/audioDevices": devices,
  "/streamRedirections": routes,
  "/volumeSettings/streamer": { masters: { stream } },
};
const sonar = http.createServer((req, res) => {
  if (req.method === "GET" && Object.hasOwn(replies, req.url)) {
    res.end(JSON.stringify(replies[req.url]));
    return;
  }
  if (req.method === "PUT") {
    if (req.url === "/volumeSettings/streamer/monitoring/master/isMuted/true") {
      stream.monitoring.muted = true;
    } else if (req.url === "/streamRedirections/monitoring/deviceId/d1") {
      routes[0].deviceId = "d1";
    } else if (req.url === "/volumeSettings/streamer/monitoring/master/volume/0.35") {
      stream.monitoring.volume = 0.35;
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
    fs.writeFileSync("SteelSeries/GG/coreProps.json", JSON.stringify({
      ggEncryptedAddress: "127.0.0.1:" + gg.address().port,
    }));
  });
});

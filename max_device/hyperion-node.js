// Socket half of the Hyperion device, run by [node.script]. It passes each
// newline-terminated JSON request to hyperion.js and writes back the reply.
const net = require("net");
const max = require("max-api");

const FIRST_PORT = 9879;
const PORTS = 16;
// Max drops symbols longer than about 4-8 kB, so JSON crosses in pieces.
const CHUNK = 2000;

const waiting = new Map();
let nextKey = 1;

max.addHandler("reply", (key, index, count, piece) => {
  const request = waiting.get(key);
  if (!request) return;
  request.pieces[index] = String(piece).slice(1);
  if (++request.received === count) {
    waiting.delete(key);
    request.socket.write(request.pieces.join("") + "\n");
  }
});

async function forward(socket, line) {
  const key = nextKey++;
  waiting.set(key, { socket, pieces: [], received: 0 });
  const count = Math.ceil(line.length / CHUNK);
  for (let i = 0; i < count; i++) {
    // The "~" stops Max reading a piece such as "12" as a number.
    await max.outlet("request", key, i, count, "~" + line.slice(i * CHUNK, (i + 1) * CHUNK));
  }
}

const server = net.createServer((socket) => {
  let buffer = "";
  socket.setEncoding("utf8");
  socket.on("error", () => {});
  socket.on("close", () => {
    for (const [key, request] of waiting) if (request.socket === socket) waiting.delete(key);
  });
  socket.on("data", (data) => {
    buffer += data;
    // A web page can POST to localhost. Its first line is never JSON, so
    // hanging up here keeps the body from being run as a command.
    if (buffer[0] !== "{") return socket.destroy();
    let end;
    while ((end = buffer.indexOf("\n")) >= 0) {
      const line = buffer.slice(0, end);
      buffer = buffer.slice(end + 1);
      if (line) forward(socket, line);
    }
  });
});

let port = FIRST_PORT;
server.on("error", (e) => {
  if (e.code === "EADDRINUSE" && port < FIRST_PORT + PORTS - 1) {
    server.listen(++port, "127.0.0.1");
  } else {
    max.post(`Hyperion could not listen: ${e.message}`, max.POST_LEVELS.ERROR);
  }
});
server.on("listening", () => {
  max.outlet("port", port);
  max.post(`Hyperion is listening on port ${port}`);
});
server.listen(port, "127.0.0.1");

// A remote endpoint that always answers 401.
//
// The supervisor reads a 401 as "this server wants a sign-in", so this
// fixture produces the "Needs sign-in" state for real, without inventing
// anything in the interface.
//
//   node mcp-unauthorized-server.js 8788
//
// The port is written to stdout so the test can pick a free one.

const http = require("http");

const port = Number(process.argv[2] || 8788);

const server = http.createServer((request, response) => {
  /* Any request is refused with an authentication challenge. */
  response.writeHead(401, {
    "Content-Type": "application/json",
    "WWW-Authenticate": 'Bearer realm="xeloxy-ui-smoke"',
  });
  response.end(
    JSON.stringify({
      error: "unauthorized",
      error_description: "This server asks the person to sign in before it will talk.",
    }),
  );
});

server.listen(port, "127.0.0.1", () => {
  process.stdout.write(`${JSON.stringify({ ready: true, port })}\n`);
});

process.on("SIGTERM", () => server.close(() => process.exit(0)));
process.on("SIGINT", () => server.close(() => process.exit(0)));

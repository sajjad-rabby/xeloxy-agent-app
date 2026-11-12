// A real MCP server, used by the UI smoke test.
//
// It speaks newline-delimited JSON-RPC over stdio, which is what the XELOXY
// supervisor expects from a local process. It answers `initialize` and
// `tools/list`, and nothing else: the supervisor only asks for those two.
//
// The server is deliberately tiny and has no dependencies, so the smoke test
// can rely on it without installing anything.

let buffer = "";

process.stdin.setEncoding("utf8");
process.stdin.on("data", (chunk) => {
  buffer += chunk;
  let newline = buffer.indexOf("\n");
  while (newline >= 0) {
    const line = buffer.slice(0, newline).trim();
    buffer = buffer.slice(newline + 1);
    if (line) {
      const answer = handle(line);
      if (answer) {
        process.stdout.write(`${JSON.stringify(answer)}\n`);
      }
    }
    newline = buffer.indexOf("\n");
  }
});

process.stdin.on("end", () => process.exit(0));

function handle(line) {
  let request;
  try {
    request = JSON.parse(line);
  } catch {
    return null;
  }
  const id = request.id ?? null;

  switch (request.method) {
    case "initialize":
      return {
        jsonrpc: "2.0",
        id,
        result: {
          protocolVersion: "2024-11-05",
          capabilities: { tools: {} },
          serverInfo: { name: "xeloxy-ui-smoke", version: "1.0.0" },
        },
      };
    case "tools/list":
      return {
        jsonrpc: "2.0",
        id,
        result: {
          tools: [
            {
              name: "echo",
              description: "Returns the text it is given. Used to prove the server is alive.",
              inputSchema: {
                type: "object",
                properties: { text: { type: "string" } },
                required: ["text"],
              },
            },
          ],
        },
      };
    default:
      if (id === null) return null;
      return {
        jsonrpc: "2.0",
        id,
        error: { code: -32601, message: `Method not found: ${request.method}` },
      };
  }
}

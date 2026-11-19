/* The only place in the frontend that talks to the backend.
   Every call goes through api(); no other module uses fetch(). */

export class ApiError extends Error {
  constructor(message, status, body) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.body = body;
  }
}

export async function api(path, options = {}) {
  const init = {
    method: options.method || "GET",
    headers: { Accept: "application/json" },
  };
  if (options.body !== undefined) {
    init.headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(options.body);
  }

  let response;
  try {
    response = await fetch(path, init);
  } catch (err) {
    throw new ApiError("The app could not reach the local server.", 0, null);
  }

  const text = await response.text();
  let body = null;
  if (text) {
    try {
      body = JSON.parse(text);
    } catch {
      body = text;
    }
  }

  if (!response.ok) {
    const message =
      (body && typeof body === "object" && (body.error || body.message)) ||
      `The request failed (${response.status}).`;
    throw new ApiError(message, response.status, body);
  }
  return body;
}

/* The live event stream. The avatar, the engine state and the status lines
   all arrive here. */
export function events(onMessage, onError) {
  if (!window.EventSource) return null;
  const source = new EventSource("/api/events");
  source.onmessage = (event) => {
    let payload;
    try {
      payload = JSON.parse(event.data);
    } catch {
      return;
    }
    onMessage(payload);
  };
  source.onerror = (event) => {
    if (onError) onError(event);
  };
  return source;
}

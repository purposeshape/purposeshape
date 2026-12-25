"""escalation_mcp.py — the one MCP client a reify script reaches a server with.

McpSession speaks just enough streamable-HTTP MCP (initialize, then
tools/call); its call_tool returns the tool's decoded JSON payload. Each
public call (open(), or call_tool together with the initialize it opens
lazily) finishes within call_timeout_seconds or raises TimeoutError. A
transport failure drops the session, so the next call_tool re-initializes, as
a restarted server requires. A server that keeps no sessions (no
mcp-session-id on its initialize reply) is served as well. An optional caller
identity is sent as X-Escalation-Identity on every post; None sends no such
header, and a blank one is refused at construction.

A call fails one of two ways. EscalationError(tool, reason, detail): the
server answered, but did not accept the call, and reason is a ReplyFault.
Anything in TRANSPORT_ERRORS: the exchange itself failed. TimeoutError is an
OSError, so a caller's `except OSError` already covers the deadline.

escalation_url_from_mcp_config reads the endpoint a checkout declares in its
.mcp.json.
"""

import enum
import functools
import http.client
import itertools
import json
import threading
import time
import urllib.request
from dataclasses import dataclass

MCP_PROTOCOL_VERSION = "2025-03-26"
MCP_TIMEOUT_SECONDS = 30
SESSION_HEADER = "mcp-session-id"
IDENTITY_HEADER = "X-Escalation-Identity"
_POST_HEADERS = {
    "Content-Type": "application/json",
    "Accept": "application/json, text/event-stream",
}
TRANSPORT_ERRORS = (OSError, ValueError, http.client.HTTPException)


class ReplyFault(enum.StrEnum):
    """Why an answer is not an accepted call: the tool's payload refused it,
    the server answered a JSON-RPC error, the tool reported isError, the reply
    lacks the JSON object, or a field of it, that belongs there, or the reply
    body was empty."""

    REFUSED = "refused"
    RPC_ERROR = "rpc_error"
    TOOL_ERROR = "tool_error"
    UNPARSEABLE = "unparseable"
    EMPTY = "empty"


class EscalationError(Exception):
    """The server answered, but did not accept the call. `tool` names the
    tool called, or is "initialize" when the session could not be opened."""

    def __init__(self, tool, reason, detail):
        self.tool = tool
        self.reason = ReplyFault(reason)
        self.detail = detail
        super().__init__(f"{tool} {self.reason}: {detail}")


class McpConfigError(Exception):
    """A .mcp.json file does not declare a usable escalation endpoint."""


def _bounded(seconds, call):
    """call() on a daemon thread, abandoned with TimeoutError after `seconds`.
    urlopen's timeout bounds each socket operation, not the exchange, so a
    reply that trickles in would outlive it. Unlike an executor's thread, a
    daemon thread cannot hold the process open at exit."""
    finished = {}

    def run():
        try:
            finished["value"] = call()
        except BaseException as exc:
            finished["error"] = exc

    worker = threading.Thread(target=run, daemon=True)
    worker.start()
    worker.join(seconds)
    if worker.is_alive():
        raise TimeoutError(f"no complete reply within {seconds:.1f}s")
    if "error" in finished:
        raise finished["error"]
    return finished["value"]


def _exchange(request, timeout, expects_reply):
    """(reply headers, the JSON-RPC reply or None). It touches no session
    state, so a worker that _bounded abandons cannot race the next call."""
    with urllib.request.urlopen(request, timeout=timeout) as response:
        return response.headers, (read_reply(response) if expects_reply else None)


@dataclass(frozen=True)
class _OpenSession:
    """An initialized session; session_id is None when the server keeps none."""

    session_id: str | None


class McpSession:
    """A streamable-HTTP MCP client: initialize, then tools/call.

    Sends the session id the initialize reply named on every later post.
    Accepts both plain-JSON and SSE (`data:` line) reply bodies. A non-None
    identity is sent as IDENTITY_HEADER on every post, the initialize pair
    included; it must be a non-blank string, since the server reads a blank
    one as no identity at all.
    """

    def __init__(self, url, client_name, call_timeout_seconds=MCP_TIMEOUT_SECONDS, *,
                 identity=None):
        if identity is not None and not (isinstance(identity, str) and identity.strip()):
            raise ValueError(
                f"McpSession identity must be a non-blank string or None, got {identity!r}: "
                f"the server reads a blank {IDENTITY_HEADER} as no identity"
            )
        self.url = url
        self.client_name = client_name
        self.call_timeout_seconds = call_timeout_seconds
        self.identity = identity
        self._opened = None
        self._ids = itertools.count(1)

    def open(self):
        """Initialize a new session."""
        self._dropping_on_transport_failure(self._initialize, self._deadline())

    def call_tool(self, name, arguments):
        """The tool's decoded JSON payload; EscalationError if it was not accepted."""
        reply = self._dropping_on_transport_failure(
            functools.partial(self._call_tool, name, arguments), self._deadline()
        )
        return tool_payload(reply, name)

    def _deadline(self):
        return time.monotonic() + self.call_timeout_seconds

    def _dropping_on_transport_failure(self, exchange, deadline):
        try:
            return exchange(deadline)
        except TRANSPORT_ERRORS:
            self._opened = None
            raise

    def _call_tool(self, name, arguments, deadline):
        if self._opened is None:
            self._initialize(deadline)
        _, reply = self._post(
            self._request("tools/call", {"name": name, "arguments": arguments}), deadline
        )
        return reply

    def _initialize(self, deadline):
        self._opened = None
        headers, reply = self._post(
            self._request(
                "initialize",
                {
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": {"name": self.client_name, "version": "1"},
                },
            ),
            deadline,
        )
        _rpc_result(reply, "initialize")
        self._opened = _OpenSession(headers.get(SESSION_HEADER) or None)
        self._post({"jsonrpc": "2.0", "method": "notifications/initialized"}, deadline)

    def _request(self, method, params):
        return {"jsonrpc": "2.0", "id": next(self._ids), "method": method, "params": params}

    def _post(self, payload, deadline):
        """(reply headers, the JSON-RPC reply or None for a notification), all
        received before `deadline`."""
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError(f"the {self.call_timeout_seconds}s call deadline passed")
        headers = dict(_POST_HEADERS)
        if self.identity is not None:
            headers[IDENTITY_HEADER] = self.identity
        if self._opened is not None and self._opened.session_id is not None:
            headers[SESSION_HEADER] = self._opened.session_id
        request = urllib.request.Request(
            self.url, data=json.dumps(payload).encode(), headers=headers, method="POST"
        )
        return _bounded(
            remaining, functools.partial(_exchange, request, remaining, "id" in payload)
        )


def read_reply(response):
    """The JSON-RPC response a reply carries: a JSON body, or the first SSE
    `data:` line holding one. An SSE stream is not read past that line, since
    a server may hold it open."""
    if "text/event-stream" not in response.headers.get("Content-Type", ""):
        body = response.read()
        return json.loads(body) if body.strip() else None
    for line in response:
        if line.startswith(b"data:"):
            message = json.loads(line[len(b"data:"):])
            if isinstance(message, dict) and ("result" in message or "error" in message):
                return message
    raise ValueError("SSE reply ended with no JSON-RPC response")


def _rpc_result(reply, call):
    """The result object of the JSON-RPC reply to `call`; EscalationError otherwise."""
    if reply is None:
        raise EscalationError(call, ReplyFault.EMPTY, "the reply body was empty")
    if not isinstance(reply, dict):
        raise EscalationError(call, ReplyFault.UNPARSEABLE, f"not a JSON-RPC reply: {reply!r:.200}")
    if "error" in reply:
        raise EscalationError(call, ReplyFault.RPC_ERROR, str(reply["error"]))
    result = reply.get("result")
    if not isinstance(result, dict):
        raise EscalationError(call, ReplyFault.UNPARSEABLE, f"no result object: {reply!r:.200}")
    return result


def _text_of(content):
    """Every text item's text in a tools/call content list, joined; any other
    shape contributes nothing."""
    if not isinstance(content, list):
        return ""
    return "".join(
        item["text"]
        for item in content
        if isinstance(item, dict) and item.get("type") == "text" and isinstance(item.get("text"), str)
    )


def tool_payload(reply, tool_name):
    """The JSON object a tools/call reply carries, from structuredContent when
    it is one, else from its text content; EscalationError if the call was not
    accepted or the reply carries no such object."""
    result = _rpc_result(reply, tool_name)
    text = _text_of(result.get("content"))
    if result.get("isError"):
        raise EscalationError(tool_name, ReplyFault.TOOL_ERROR, text)
    payload = result.get("structuredContent")
    if not isinstance(payload, dict):
        try:
            payload = json.loads(text)
        except json.JSONDecodeError as error:
            raise EscalationError(
                tool_name, ReplyFault.UNPARSEABLE, f"payload {text!r:.200}: {error}"
            ) from error
    if not isinstance(payload, dict):
        raise EscalationError(tool_name, ReplyFault.UNPARSEABLE, f"payload is not an object: {payload!r:.200}")
    if "error" in payload:
        raise EscalationError(tool_name, ReplyFault.REFUSED, str(payload))
    return payload


def escalation_url_from_mcp_config(path):
    """mcpServers.escalation.url of a .mcp.json-shaped file; McpConfigError otherwise."""
    try:
        with open(path, encoding="utf-8") as config_file:
            config = json.load(config_file)
    except (OSError, ValueError) as error:
        raise McpConfigError(f"cannot read MCP config {path}: {error}") from error
    url = config
    for key in ("mcpServers", "escalation", "url"):
        url = url.get(key) if isinstance(url, dict) else None
    if not isinstance(url, str) or not url:
        raise McpConfigError(f"MCP config {path} declares no mcpServers.escalation.url")
    return url

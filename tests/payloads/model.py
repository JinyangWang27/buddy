"""A stand-in for a model, so that a real agent program runs without an account and costs nothing.

It answers in the formats of OpenAI (chat and responses) and Anthropic, on this machine only. It knows one trick: each
`CALL tool {"json": "arguments"}` at the end of a line of the last prompt is a tool to call, one after the other. Then it
says "Done." The last one can be `CALL together {"tool": {"json": "arguments"}, ...}`, for several tools at once, but only
in the chat format.
"""

import json
import re
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def text_of(content):
    if isinstance(content, str):
        return content
    return "\n".join(part.get("text", "") for part in content if isinstance(part, dict))


def is_result(item):
    """Whether an item of the conversation is the result of a tool."""
    content = item.get("content")
    return (
        item.get("role") == "tool"
        or item.get("type") in ("function_call_output", "custom_tool_call_output")
        or isinstance(content, list) and any(part.get("type") == "tool_result" for part in content)
    )


def next_call(items):
    """The name and the arguments of the tool to call now, or nothing if the work is done."""
    calls, done = [], 0
    for item in items:
        if is_result(item):
            done += 1
        elif item.get("role") == "user":
            # Hermes repeats the task of a subagent in a heading, once that is done.
            lines = [line for line in text_of(item["content"]).splitlines() if not line.startswith("---")]
            # An agent may put words of its own before a prompt. The first `CALL` of a line counts, the arguments may
            # hold another one, for a subagent.
            found = [match.groups() for match in map(re.compile(r"CALL (\w+) (\{.*\})").search, lines) if match]
            if found:
                calls, done = found, 0
    return calls[done] if done < len(calls) else None


def chat(call):
    delta, reason = {"role": "assistant", "content": "Done."}, "stop"
    if call:
        name, arguments = call
        together = json.loads(arguments).items() if name == "together" else [(name, json.loads(arguments))]
        functions = [{"name": name, "arguments": json.dumps(arguments)} for name, arguments in together]
        calls = [
            {"index": i, "id": f"call_{i + 1}", "type": "function", "function": function}
            for i, function in enumerate(functions)
        ]
        delta, reason = {"role": "assistant", "tool_calls": calls}, "tool_calls"
    usage = {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}
    base = {"id": "1", "object": "chat.completion.chunk", "created": 1, "model": "stand-in"}
    yield None, {**base, "choices": [{"index": 0, "delta": delta, "finish_reason": None}]}
    yield None, {**base, "choices": [{"index": 0, "delta": {}, "finish_reason": reason}], "usage": usage}


def responses(call):
    item = {"type": "message", "role": "assistant", "id": "m1", "content": [{"type": "output_text", "text": "Done."}]}
    if call:
        item = {"type": "function_call", "id": "f1", "call_id": "call_1", "name": call[0], "arguments": call[1]}
    usage = {"input_tokens": 1, "output_tokens": 1, "total_tokens": 2}
    for kind, more in [
        ("response.created", {"response": {"id": "r1"}}),
        ("response.output_item.done", {"output_index": 0, "item": item}),
        ("response.completed", {"response": {"id": "r1", "usage": usage}}),
    ]:
        yield kind, {"type": kind, **more}


def messages(call):
    block, delta, reason = {"type": "text", "text": ""}, {"type": "text_delta", "text": "Done."}, "end_turn"
    if call:
        block = {"type": "tool_use", "id": "toolu_1", "name": call[0], "input": {}}
        delta, reason = {"type": "input_json_delta", "partial_json": call[1]}, "tool_use"
    usage = {"input_tokens": 1, "output_tokens": 1}
    message = {"id": "1", "type": "message", "role": "assistant", "model": "stand-in", "content": [], "usage": usage}
    for kind, more in [
        ("message_start", {"message": message}),
        ("content_block_start", {"index": 0, "content_block": block}),
        ("content_block_delta", {"index": 0, "delta": delta}),
        ("content_block_stop", {"index": 0}),
        ("message_delta", {"delta": {"stop_reason": reason}, "usage": usage}),
        ("message_stop", {}),
    ]:
        yield kind, {"type": kind, **more}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def answer(self, kind, body):
        self.send_response(200)
        self.send_header("content-type", kind)
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.answer("application/json", b'{"object": "list", "data": [{"id": "stand-in", "object": "model"}]}')

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["content-length"])))
        formats = {"completions": chat, "responses": responses, "messages": messages}
        write = formats.get(self.path.split("?")[0].rsplit("/", 1)[-1])
        if not write or not request.get("stream"):
            return self.answer("application/json", b'{"input_tokens": 1}')
        items = request.get("messages") or request.get("input")
        body = ""
        for event, data in write(next_call(items)):
            body += (f"event: {event}\n" if event else "") + f"data: {json.dumps(data)}\n\n"
        self.answer("text/event-stream", body.encode() + b"data: [DONE]\n\n" * (write is chat))


def start():
    """Serves in the background. `server_port` of the result says where."""
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server

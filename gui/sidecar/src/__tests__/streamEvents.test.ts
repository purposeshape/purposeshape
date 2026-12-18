import { describe, it, expect } from 'vitest';
import { initialStreamState, mapStreamEvent } from '../streamEvents.js';
import type { OutboundMessage } from '../types.js';
import { MCP_TOOL_ROUND_TRIP, readClaudeStreamFixture } from './claudeStreamFixture.js';

function fold(events: unknown[]) {
  let state = initialStreamState('inv-1');
  const outputs: OutboundMessage[] = [];
  for (const event of events) {
    const step = mapStreamEvent(event, state);
    outputs.push(...step.outputs);
    state = step.state;
  }
  return { outputs, state };
}

function assistant(content: unknown, messageId: string | null = 'msg_1') {
  const message = messageId === null ? { content } : { id: messageId, content };
  return { type: 'assistant', message };
}

function user(content: unknown) {
  return { type: 'user', message: { role: 'user', content }, parent_tool_use_id: null, session_id: 'sess-1' };
}

const text = (t: string) => ({ type: 'text', text: t });
const thinking = (t: string) => ({ type: 'thinking', thinking: t });
const toolUse = (id: string, name: string, input?: Record<string, unknown>) =>
  input === undefined ? { type: 'tool_use', id, name } : { type: 'tool_use', id, name, input };
const toolResultBlock = (toolUseId: string, content: unknown) =>
  ({ type: 'tool_result', tool_use_id: toolUseId, content });

const textDelta = (content: string) => ({ type: 'text_delta', id: 'inv-1', content });
const thinkingDelta = (content: string) => ({ type: 'thinking_delta', id: 'inv-1', content });

describe('mapStreamEvent: deltas within a turn', () => {
  it('emits only the new suffix of a growing text block', () => {
    const { outputs } = fold([assistant([text('Hel')]), assistant([text('Hello')])]);
    expect(outputs).toEqual([textDelta('Hel'), textDelta('lo')]);
  });

  it('emits only the new suffix of a growing thinking block', () => {
    const { outputs } = fold([assistant([thinking('Let')]), assistant([thinking('Let me')])]);
    expect(outputs).toEqual([thinkingDelta('Let'), thinkingDelta(' me')]);
  });
});

describe('mapStreamEvent: turn boundary', () => {
  it('restarts the text offset when message.id changes, even for a longer new turn', () => {
    const { outputs } = fold([
      assistant([text('Hi')], 'msg_1'),
      assistant([text('Hello, a much longer second turn')], 'msg_2'),
    ]);
    expect(outputs).toEqual([textDelta('Hi'), textDelta('Hello, a much longer second turn')]);
  });

  it('restarts the thinking offset when message.id changes, even for a longer new turn', () => {
    const { outputs } = fold([
      assistant([thinking('Hm')], 'msg_1'),
      assistant([thinking('Let me reason about this at length')], 'msg_2'),
    ]);
    expect(outputs).toEqual([thinkingDelta('Hm'), thinkingDelta('Let me reason about this at length')]);
  });

  it('notices a missing message.id exactly once, first, without resetting offsets', () => {
    const { outputs } = fold([
      assistant([text('Hello')], null),
      assistant([text('Hello world')], null),
    ]);
    const notices = outputs.filter((o) => o.type === 'notice');
    expect(notices).toHaveLength(1);
    expect(outputs[0]).toMatchObject({ type: 'notice', id: 'inv-1', code: 'degraded_turn_boundary' });
    expect(outputs[0]).toHaveProperty('message', expect.stringMatching(/message\.id/));
    expect(outputs.slice(1)).toEqual([textDelta('Hello'), textDelta(' world')]);
  });

  it('keeps the offset across an event missing message.id, then restarts at the next new id', () => {
    const { outputs } = fold([
      assistant([text('Hello')], 'msg_1'),
      assistant([text('Hello world')], null),
      assistant([text('Goodbye')], 'msg_2'),
    ]);
    expect(outputs.filter((o) => o.type === 'notice')).toHaveLength(1);
    expect(outputs.filter((o) => o.type !== 'notice')).toEqual([
      textDelta('Hello'),
      textDelta(' world'),
      textDelta('Goodbye'),
    ]);
  });
});

describe('mapStreamEvent: tool blocks', () => {
  it('emits one tool_call for a tool_use repeated by later partial events', () => {
    const block = toolUse('toolu_1', 'reify_x');
    const { outputs } = fold([assistant([block]), assistant([block]), assistant([text('ok'), block])]);
    expect(outputs.filter((o) => o.type === 'tool_call')).toEqual([
      { type: 'tool_call', id: 'inv-1', tool_use_id: 'toolu_1', tool_name: 'reify_x', tool_input: {} },
    ]);
  });

  it('forwards the tool_use input when present', () => {
    const { outputs } = fold([assistant([toolUse('toolu_1', 'reify_x', { path: 'a.ri' })])]);
    expect(outputs).toEqual([
      { type: 'tool_call', id: 'inv-1', tool_use_id: 'toolu_1', tool_name: 'reify_x', tool_input: { path: 'a.ri' } },
    ]);
  });

  it('names a tool_result block after its registered tool_use', () => {
    const { outputs } = fold([
      assistant([toolUse('toolu_1', 'reify_x')]),
      user([toolResultBlock('toolu_1', 'the result')]),
    ]);
    expect(outputs.at(-1)).toEqual({ type: 'tool_result', id: 'inv-1', tool_name: 'reify_x', result: 'the result' });
  });

  it('names a tool_result block after a tool_use announced in an earlier turn', () => {
    const { outputs } = fold([
      assistant([toolUse('toolu_1', 'reify_x')], 'msg_1'),
      assistant([text('Checking.')], 'msg_2'),
      user([toolResultBlock('toolu_1', 'the result')]),
    ]);
    expect(outputs.at(-1)).toEqual({ type: 'tool_result', id: 'inv-1', tool_name: 'reify_x', result: 'the result' });
  });

  it('names a tool_result block for an unregistered tool_use with the empty string', () => {
    const { outputs } = fold([user([toolResultBlock('toolu_unknown', { ok: true })])]);
    expect(outputs).toEqual([{ type: 'tool_result', id: 'inv-1', tool_name: '', result: { ok: true } }]);
  });

  it("maps a user event's tool_result with no turn-boundary notice, keeping the turn's text offset", () => {
    const { state: registered } = fold([assistant([toolUse('toolu_1', 'reify_x')], 'msg_0')]);
    const events = [
      assistant([text('Hel')], 'msg_1'),
      user([toolResultBlock('toolu_1', 'r')]),
      assistant([text('Hello')], 'msg_1'),
    ];
    const outputs: OutboundMessage[] = [];
    let state = registered;
    for (const event of events) {
      const step = mapStreamEvent(event, state);
      outputs.push(...step.outputs);
      state = step.state;
    }
    expect(outputs.filter((o) => o.type === 'notice')).toEqual([]);
    expect(outputs.filter((o) => o.type === 'text_delta')).toEqual([textDelta('Hel'), textDelta('lo')]);
    expect(outputs.filter((o) => o.type === 'tool_result')).toEqual([
      { type: 'tool_result', id: 'inv-1', tool_name: 'reify_x', result: 'r' },
    ]);
  });

  it.each([
    ['whose content is a string', user('Please continue.')],
    ['holding only a text block', user([text('Please continue.')])],
  ])('maps a user event %s to nothing with the same state', (_label, event) => {
    const { state: registered } = fold([assistant([toolUse('toolu_1', 'reify_x')])]);
    const step = mapStreamEvent(event, registered);
    expect(step.outputs).toEqual([]);
    expect(step.state).toBe(registered);
    expect(step.finished).toBeUndefined();
  });
});

describe('mapStreamEvent: the CLI-shaped tool round trip', () => {
  it('maps the tool_use and the tool_result its user event carries, then the final text', async () => {
    const events = (await readClaudeStreamFixture(MCP_TOOL_ROUND_TRIP)).map((line) => JSON.parse(line));
    const fixtureResult = events.find((event) => event.type === 'user').message.content[0].content;

    const { outputs } = fold(events);

    expect(outputs.map((o) => o.type)).toEqual(['tool_call', 'tool_result', 'text_delta']);
    const [toolCall, toolResult] = outputs as any[];
    expect(toolResult.tool_name).toBe(toolCall.tool_name);
    expect(toolResult.result).toBe(fixtureResult);
    expect(toolResult.id).toBe('inv-1');
    expect(toolCall).toEqual({
      type: 'tool_call',
      id: 'inv-1',
      tool_use_id: 'toolu_fixture_1',
      tool_name: 'reify_get_parameters',
      tool_server: 'reify-debug',
      tool_input: {},
    });
    expect(toolResult).toEqual({
      type: 'tool_result',
      id: 'inv-1',
      tool_name: 'reify_get_parameters',
      tool_server: 'reify-debug',
      result: fixtureResult,
    });
  });
});

describe('mapStreamEvent: tool identity', () => {
  it("splits an MCP tool's CLI name into its server and its name on that server", () => {
    const { outputs } = fold([
      assistant([toolUse('toolu_1', 'mcp__reify-debug__reify_update_source', { content: 'x' })]),
      user([toolResultBlock('toolu_1', 'ok')]),
    ]);
    expect(outputs).toEqual([
      {
        type: 'tool_call',
        id: 'inv-1',
        tool_use_id: 'toolu_1',
        tool_name: 'reify_update_source',
        tool_server: 'reify-debug',
        tool_input: { content: 'x' },
      },
      { type: 'tool_result', id: 'inv-1', tool_name: 'reify_update_source', tool_server: 'reify-debug', result: 'ok' },
    ]);
  });

  it('keeps a built-in tool name whole and gives it no server', () => {
    const { outputs } = fold([
      assistant([toolUse('toolu_1', 'Read', { file_path: 'a.ri' })]),
      user([toolResultBlock('toolu_1', 'contents')]),
    ]);
    const [toolCall, toolResult] = outputs;
    expect(toolCall).toMatchObject({ type: 'tool_call', tool_name: 'Read' });
    expect(toolCall).not.toHaveProperty('tool_server');
    expect(toolResult).toMatchObject({ type: 'tool_result', tool_name: 'Read' });
    expect(toolResult).not.toHaveProperty('tool_server');
  });

  it("splits at the first '__' after the mcp__ prefix", () => {
    const { outputs } = fold([assistant([toolUse('toolu_1', 'mcp__reify-debug__a__b')])]);
    expect(outputs).toEqual([
      { type: 'tool_call', id: 'inv-1', tool_use_id: 'toolu_1', tool_name: 'a__b', tool_server: 'reify-debug', tool_input: {} },
    ]);
  });

  it('keeps an mcp__ name with no second separator whole, with no server', () => {
    const { outputs } = fold([assistant([toolUse('toolu_1', 'mcp__lonely')])]);
    expect(outputs).toEqual([
      { type: 'tool_call', id: 'inv-1', tool_use_id: 'toolu_1', tool_name: 'mcp__lonely', tool_input: {} },
    ]);
    expect(outputs[0]).not.toHaveProperty('tool_server');
  });
});

describe('mapStreamEvent: result event', () => {
  it('reports the turn finished with the result session id, emitting nothing', () => {
    const { state: registered } = fold([assistant([toolUse('toolu_1', 'reify_x')])]);
    const step = mapStreamEvent({ type: 'result', session_id: 'sess-1' }, registered);
    expect(step.outputs).toEqual([]);
    expect(step.finished).toEqual({ sessionId: 'sess-1' });
    expect(step.state).toBe(registered);
  });

  it.each([
    ['no session id', { type: 'result' }],
    ['an empty session id', { type: 'result', session_id: '' }],
  ])('does not report the turn finished for a result carrying %s', (_label, event) => {
    const step = mapStreamEvent(event, initialStreamState('inv-1'));
    expect(step.outputs).toEqual([]);
    expect(step.finished).toBeUndefined();
  });

  it('never reports an assistant event as finishing the turn', () => {
    const step = mapStreamEvent(assistant([text('Hi')]), initialStreamState('inv-1'));
    expect(step.finished).toBeUndefined();
  });
});

describe('mapStreamEvent: unrecognised input', () => {
  it.each([
    ['a system event', { type: 'system', subtype: 'init' }],
    ['a user event carrying no tool_result', { type: 'user', message: { role: 'user', content: [] } }],
    ['a stream_event', { type: 'stream_event', event: { type: 'content_block_delta' } }],
    ['null', null],
    ['a number', 42],
    ['a string', 'x'],
    ['an array', []],
  ])('maps %s to nothing and returns the same state', (_label, event) => {
    const state = initialStreamState('inv-1');
    const step = mapStreamEvent(event, state);
    expect(step.outputs).toEqual([]);
    expect(step.state).toBe(state);
    expect(step.finished).toBeUndefined();
  });

  it('skips unrecognised block kinds but still maps their siblings', () => {
    const { outputs } = fold([assistant([{ type: 'server_tool_use', id: 'srv_1' }, text('Hi')])]);
    expect(outputs).toEqual([textDelta('Hi')]);
  });
});

describe('mapStreamEvent: malformed recognised events', () => {
  it('throws naming message.content when content is not an array', () => {
    expect(() => mapStreamEvent(assistant({ type: 'text', text: 'x' }), initialStreamState('inv-1')))
      .toThrow(/message\.content/);
  });

  it('throws naming message.content when a content entry is not an object', () => {
    expect(() => mapStreamEvent(assistant([null]), initialStreamState('inv-1')))
      .toThrow(/message\.content/);
  });

  it('throws naming message.content when a user event\'s content is neither an array nor a string', () => {
    expect(() => mapStreamEvent(user({ type: 'tool_result', tool_use_id: 'toolu_1' }), initialStreamState('inv-1')))
      .toThrow(/malformed user event: message\.content/);
  });

  it('throws naming message.content when a user content entry is not an object', () => {
    expect(() => mapStreamEvent(user([toolResultBlock('toolu_1', 'r'), 'oops']), initialStreamState('inv-1')))
      .toThrow(/message\.content/);
  });
});

describe('mapStreamEvent: purity', () => {
  it('never mutates the input state and returns a new state when anything changed', () => {
    const { state: registered } = fold([assistant([text('Hel'), toolUse('toolu_1', 'reify_x')])]);
    const events = [
      assistant([text('Hello'), toolUse('toolu_1', 'reify_x'), toolUse('toolu_2', 'reify_x')]),
      assistant([text('Hi')], 'msg_2'),
      assistant([text('No id')], null),
    ];
    for (const event of events) {
      const snapshot = structuredClone(registered);
      const step = mapStreamEvent(event, registered);
      expect(registered).toEqual(snapshot);
      expect(step.state).not.toBe(registered);
    }
  });
});

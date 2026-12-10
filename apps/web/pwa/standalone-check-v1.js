import { start as startCheck } from './phone-check-v1.js';

export function start(options) {
  startCheck({ ...options, watchStartup, makeSubmission });
}

function step(state, event) {
  const begin = request => [{ kind: 'sending', request }, request];
  if (event.kind === 'submit') {
    if (state.kind !== 'sending' && state.kind !== 'queued' && state.kind !== 'delegated') {
      return begin(event.request);
    }
    if (state.kind !== 'delegated' && state.request.body === event.request.body) {
      return [{ kind: 'sending', request: state.request }, null];
    }
    return [{ kind: 'queued', request: state.request, next: event.request }, null];
  }
  if (event.kind === 'beacon-accepted') {
    if (state.kind !== 'queued' || state.next.id !== event.id) return [state, null];
    return [{ kind: 'delegated', request: state.request }, null];
  }
  if (state.request?.id !== event.id) return [state, null];
  if (state.kind === 'queued') return begin(state.next);
  if (state.kind === 'delegated') return [{ kind: 'beaconed' }, null];
  return [{ kind: event.result }, null];
}

// Manual and automatic reports share one transport. A newer summary follows
// the current request, and only the latest submitted result is shown.
function makeSubmission(post, show) {
  let state = { kind: 'idle' };
  const status = () => {
    if (state.kind === 'queued' || state.kind === 'delegated') return 'sending';
    return state.kind;
  };
  function dispatch(event) {
    const [next, request] = step(state, event);
    const previous = status();
    state = next;
    if (status() !== previous) show(status());
    if (request) {
      const finish = result => dispatch({ kind: 'finished', id: request.id, result });
      post(request.body).then(() => finish('sent'), () => finish('error'));
    }
  }
  return {
    status,
    submit: body => dispatch({ kind: 'submit', request: { body, id: Symbol() } }),
    pageHidden(snapshot, beacon) {
      if (state.kind === 'queued') {
        const { id, body } = state.next;
        if (beacon(body)) dispatch({ kind: 'beacon-accepted', id });
      } else if (state.kind === 'idle' || state.kind === 'error') {
        beacon(snapshot());
      }
    },
  };
}

// The standalone page owns its deadlines and records its outcome even if this
// optional module takes longer to arrive than the app's first frame.
function watchStartup({ stageSet, secs, last, marks, firstFrame, summarize }) {
  function reportStage({ name, value, at, item, summary }) {
    switch (name) {
      case 'compiled':
        stageSet('compiled', 'ok', `module compiled at ${secs(at)}`);
        break;
      case 'presented':
        firstFrame(at);
        break;
      case 'error':
        stageSet(item, 'fail', `error at ${secs(at)}: ${value} · ${last()}`);
        break;
      case 'deadline':
        stageSet('firstframe', 'fail', `no first frame 30 s after boot · ${last()}${value?.trim() ? ` · page says: ${value.trim()}` : ''} · ${marks() || 'no marks'}`);
        break;
    }
    if (summary) summarize();
  }
  for (const stage of window.highstateStartupStages ?? []) reportStage(stage);
  document.addEventListener('highstatestartupstage', event => reportStage(event.detail));
}

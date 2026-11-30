// Injected into the official website (https://susuantoken.com) only. Runs in
// the page's own context so requests carry the page's login; only results
// (never the login token) are passed to the native side.
(function () {
  var ORIGIN = 'https://susuantoken.com';
  if (location.origin !== ORIGIN || window.__susuan) return;

  function post(msg) {
    try { window.ipc.postMessage(JSON.stringify(msg)); } catch (e) {}
  }
  function token() { return localStorage.getItem('auth_token'); }
  function user() {
    try { return JSON.parse(localStorage.getItem('auth_user') || 'null'); } catch (e) { return null; }
  }

  var last = null;
  function report() {
    var t = token();
    var state = t ? 'in' : 'out';
    if (state === last) return;
    last = state;
    var u = user();
    post({ kind: 'auth', state: state, user: u ? { id: u.id, email: u.email || '', username: u.username || '' } : null });
  }
  setInterval(report, 700);
  document.addEventListener('DOMContentLoaded', report);

  var refreshing = null;
  function tryRefresh(staleToken) {
    if (refreshing) return refreshing;
    refreshing = (async function () {
      try {
        await new Promise(function (res) { setTimeout(res, 800); });
        var cur = token();
        if (cur && cur !== staleToken) return true;
        var rt = localStorage.getItem('refresh_token');
        if (!rt) return false;
        var r = await fetch('/api/v1/auth/refresh', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ refresh_token: rt }),
          credentials: 'same-origin'
        });
        if (!r.ok) return false;
        var j = await r.json();
        var d = j && j.data;
        if (!d || !d.access_token) return false;
        localStorage.setItem('auth_token', d.access_token);
        if (d.refresh_token) localStorage.setItem('refresh_token', d.refresh_token);
        if (d.expires_at) localStorage.setItem('token_expires_at', String(d.expires_at));
        return true;
      } catch (e) {
        return false;
      } finally {
        refreshing = null;
      }
    })();
    return refreshing;
  }

  function expireSession() {
    ['auth_token', 'refresh_token', 'token_expires_at'].forEach(function (k) { localStorage.removeItem(k); });
    last = null;
    report();
  }

  async function apiRaw(fullPath, opts, allowRetry) {
    opts = opts || {};
    var usedToken = token();
    var headers = Object.assign({ 'Authorization': 'Bearer ' + usedToken, 'Content-Type': 'application/json' }, opts.headers || {});
    var r = await fetch(fullPath, Object.assign({}, opts, { headers: headers, credentials: 'same-origin' }));
    if (r.status === 401 && allowRetry !== false) {
      if (await tryRefresh(usedToken)) return apiRaw(fullPath, opts, false);
      expireSession();
    }
    return r;
  }

  async function api(path, opts) {
    var r = await apiRaw('/api/v1' + path, opts, true);
    var text = await r.text();
    var j = null;
    try { j = JSON.parse(text); } catch (e) {}
    if (r.status === 401) throw new Error('登录已过期，请点上方「登录 / 注册」重新登录');
    if (!j) throw new Error('服务器返回异常（HTTP ' + r.status + '）');
    if (!r.ok || (j.code !== undefined && j.code !== 0)) throw new Error(j.message || ('请求失败（HTTP ' + r.status + '）'));
    return { status: r.status, data: j.data };
  }

  async function profile() {
    var p = (await api('/user/profile')).data || {};
    return { id: p.id, email: p.email || '', username: p.username || '', balance: p.balance };
  }

  async function catalog() {
    // Prefer the dedicated user-scoped catalog; only a missing endpoint falls back.
    var r = await apiRaw('/api/v1/connect/catalog', {}, true);
    if (r.status !== 404) {
      var text = await r.text();
      var j = null;
      try { j = JSON.parse(text); } catch (e) {}
      if (r.status === 401) throw new Error('登录已过期，请点上方「登录 / 注册」重新登录');
      if (!r.ok || !j || (j.code !== undefined && j.code !== 0) || !j.data) {
        throw new Error((j && j.message) || '读取分组目录失败，请稍后重试');
      }
      return {
        source: 'online',
        groups: (j.data.groups || []).filter(function (g) { return g.status === undefined || g.status === 'ready'; }).map(function (g) {
          var targets = {};
          (g.models || []).forEach(function (m) { targets[m.id] = m.targets || []; });
          return {
            id: g.id, name: g.name || '', platform: g.platform || '', rate: g.rate_multiplier || 0,
            allowMessages: null,
            models: (g.models || []).map(function (m) { return m.id; }),
            modelTargets: targets,
            recommended: g.recommended || {}
          };
        })
      };
    }
    var groups = (await api('/groups/available')).data || [];
    var rates = {};
    try { rates = (await api('/groups/rates')).data || {}; } catch (e) {}
    var hints = {};
    try {
      var channels = (await api('/channels/available')).data || [];
      channels.forEach(function (c) {
        (c.platforms || []).forEach(function (s) {
          var names = (s.supported_models || []).map(function (m) { return m.name; }).filter(Boolean);
          (s.groups || []).forEach(function (g) {
            hints[g.id] = (hints[g.id] || []).concat(names);
          });
        });
      });
    } catch (e) {}
    return {
      source: 'legacy',
      groups: groups.filter(function (g) { return g.status === 'active'; }).map(function (g) {
        return {
          id: g.id, name: g.name || '', platform: g.platform || '',
          rate: rates[g.id] !== undefined ? rates[g.id] : (g.rate_multiplier || 0),
          allowMessages: g.allow_messages_dispatch === undefined ? null : g.allow_messages_dispatch,
          models: hints[g.id] || [], modelTargets: null, recommended: {}
        };
      })
    };
  }

  async function sha256Hex(s) {
    var buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s));
    return Array.from(new Uint8Array(buf)).map(function (b) { return b.toString(16).padStart(2, '0'); }).join('');
  }

  // Reuse the key previous Connect versions created for this account+group,
  // otherwise create one (idempotent). Never deletes keys.
  async function prepare(args) {
    var me = await profile();
    if (!me.id) throw new Error('无法读取账号信息，请重新登录');
    var name = 'LoongPort/a' + me.id + '/' + args.platform + '/' + args.groupId;
    var found = null;
    for (var page = 1; page <= 50 && !found; page++) {
      var res = (await api('/keys?page=' + page + '&page_size=100&search=' + encodeURIComponent(name))).data || {};
      (res.items || []).forEach(function (k) {
        var live = !k.expires_at || new Date(k.expires_at).getTime() > Date.now();
        if (!found && k.name === name && k.user_id === me.id && k.group_id === args.groupId && k.status === 'active' && k.key && live) found = k;
      });
      if (page >= (res.pages || 1)) break;
    }
    var created = false;
    if (!found) {
      var idem = await sha256Hex(me.id + '/' + name);
      found = (await api('/keys', { method: 'POST', headers: { 'Idempotency-Key': idem }, body: JSON.stringify({ name: name, group_id: args.groupId }) })).data;
      created = true;
      if (!found || !found.key) throw new Error('服务器没有返回可用的密钥');
      if (found.group_id !== undefined && found.group_id !== args.groupId) throw new Error('返回的密钥不属于所选分组，已停止');
    }
    var mr = await fetch('/v1/models', { headers: { 'Authorization': 'Bearer ' + found.key } });
    if (!mr.ok) throw new Error('读取该分组模型列表失败（HTTP ' + mr.status + '），已取得的密钥会保留复用');
    var mj = await mr.json();
    var models = (mj.data || []).map(function (m) { return m.id; }).filter(Boolean);
    return { key: found.key, models: models, created: created, account: me.email || me.username || String(me.id) };
  }

  async function test(args) {
    var started = Date.now();
    var cleanModel = String(args.model || '').replace(/\[1m\]$/i, '');
    var r = args.protocol === 'messages'
      ? await fetch('/v1/messages', {
          method: 'POST',
          headers: {
            'Authorization': 'Bearer ' + args.key,
            'x-api-key': args.key,
            'Content-Type': 'application/json',
            'anthropic-version': '2023-06-01'
          },
          body: JSON.stringify({ model: cleanModel, max_tokens: 16, messages: [{ role: 'user', content: 'Reply only OK.' }] })
        })
      : await fetch('/v1/responses', {
          method: 'POST',
          headers: { 'Authorization': 'Bearer ' + args.key, 'Content-Type': 'application/json' },
          body: JSON.stringify({
            model: cleanModel,
            input: [{ role: 'user', content: [{ type: 'input_text', text: 'Reply only OK.' }] }],
            stream: true,
            store: false
          })
        });
    if (!r.ok) {
      var text = await r.text();
      if (r.status === 401) throw new Error('密钥已失效，请重新点击一键配置');
      if (r.status === 402) throw new Error('账号余额或套餐额度不足，请先点上方「充值」后再试');
      if (r.status === 403) throw new Error('该分组没有此软件需要的协议或模型权限，请换一个分组');
      if (r.status === 429 || r.status >= 500) {
        return { ms: Date.now() - started, warning: '线路当前较忙（HTTP ' + r.status + '），密钥已就绪，已继续写入配置' };
      }
      var msg = text;
      try { msg = (JSON.parse(text).error && JSON.parse(text).error.message) || text; } catch (e) {}
      throw new Error('线路测试未通过（HTTP ' + r.status + '）：' + String(msg).slice(0, 180));
    }
    if (r.body && r.body.getReader) {
      try {
        var reader = r.body.getReader();
        await reader.read();
        await reader.cancel();
      } catch (e) {}
    } else {
      await r.text();
    }
    return { ms: Date.now() - started };
  }

  function logout() {
    ['auth_token', 'refresh_token', 'token_expires_at', 'auth_user'].forEach(function (k) { localStorage.removeItem(k); });
    location.href = '/login';
    return {};
  }

  var ops = { profile: profile, catalog: catalog, prepare: prepare, test: test, logout: logout };
  window.__susuan = {
    reauth: function () { last = null; report(); },
    run: async function (id, op, args) {
      try {
        if (!ops[op]) throw new Error('unknown op');
        if (op !== 'logout' && !token()) throw new Error('请先登录速算通');
        var data = await ops[op](args || {});
        post({ kind: 'result', id: id, ok: true, data: data });
      } catch (e) {
        post({ kind: 'result', id: id, ok: false, error: String((e && e.message) || e) });
      }
    }
  };
  post({ kind: 'ready' });
  report();
})();

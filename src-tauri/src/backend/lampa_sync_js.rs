//! Upgraded `lampa-sync.js` v1.8.8 generator:
//! - Bidirectional exact playback sync (`GET` + `POST /api/playback-position`)
//! - Samsung Tizen AVPlay + HTML5 readiness-aware seek (`PlayerVideo.listener` + `webapis.avplay`)
//! - Android APK bridge hooks (`Lampa.Player.play`, `Lampa.Android.*`, `torrent_file`) + `fetch keepalive`
//! - Teardown rollback guard (`lastGoodPos`) + offline queue tag (`from_queue: true`)
//! - Load diagnostic ping (`GET /api/lampa-ping`) reporting plugin version, player & JS bridge probes
//! - Automatic `Lampa.Timeline` & `file_view` hydration from AsrX (including cross-release canonical fallback)
//! - External Android player capture (Vimu / MX / VLC / Nova) via `Lampa.Timeline.update` interception
//! - Offline `localStorage` queue (`asrx_sync_queue_v1`) with LWW timestamping for PC-asleep scenarios
//! - Built-in "AsrX Sync" menu inside Lampa Settings (`Lampa.SettingsApi`)

const LAMPA_SYNC_JS_TEMPLATE: &str = r#"(function(){
  var cfg = __ASRX_CFG__;
  window.ASRX_LAN_BRIDGE = cfg;
  var PLUGIN_VER = '1.8.8';
  var QUEUE_KEY = 'asrx_sync_queue_v1';
  var LAST_META_KEY = 'asrx_last_meta_v1';
  var MAX_QUEUE = 80;
  console.log('AsrX LAN Bridge ready v' + PLUGIN_VER + ':', cfg);

  function extractHash(u) {
    if (!u || typeof u !== 'string') return '';
    var m = u.match(/[?&]link=([a-fA-F0-9]{40})/i) || u.match(/\/play\/([a-fA-F0-9]{40})/i) || u.match(/\b([a-fA-F0-9]{40})\b/);
    return m ? m[1].toLowerCase() : '';
  }
  function extractIdx(u) {
    if (!u || typeof u !== 'string') return 0;
    var m = u.match(/[?&]index=(\d+)/i);
    return m ? parseInt(m[1], 10) || 0 : 0;
  }
  function looksLikeSeries(d, rawEp, plLen, fileName) {
    if (plLen > 1 || rawEp > 1) return true;
    var fn = (fileName || '') + ' ' + ((d && d.title) || '');
    if (/\bs\d{1,2}[\s._-]*e\d{1,3}\b/i.test(fn)) return true;
    if (/\b\d{1,2}x\d{1,3}\b/i.test(fn)) return true;
    if (/(серия|выпуск|\bep\.?\s*\d+|\bepisode\s*\d+)/i.test(fn)) return true;
    if (d && d.card && (d.card.first_air_date || d.card.number_of_seasons > 0 || d.card.original_name)) return true;
    return false;
  }
  function pad2(n) {
    n = Math.max(0, Math.floor(n || 0));
    return (n < 10 ? '0' : '') + n;
  }
  function canonicalPrefixFromCard(card) {
    if (!card) return '';
    var kp = card.kinopoisk_id || card.kp_id || 0;
    var imdb = card.imdb_id || '';
    if (kp && parseInt(kp, 10) > 0) return 'kp:' + parseInt(kp, 10);
    if (typeof imdb === 'string' && /^tt\d+$/i.test(imdb.trim())) return 'tt:' + imdb.trim().toLowerCase();
    return '';
  }
  function parseSeasonEpCode(text) {
    var fn = String(text || '');
    var se = fn.match(/\bs(\d{1,2})[\s._-]*e(\d{1,3})\b/i) || fn.match(/\b(\d{1,2})x(\d{1,3})\b/i);
    if (se) return 's' + pad2(parseInt(se[1], 10)) + 'e' + pad2(parseInt(se[2], 10));
    return '';
  }
  function buildCanonicalKey(d, isMovie, epIdx, fileName) {
    var prefix = canonicalPrefixFromCard(d && d.card);
    if (!prefix) return '';
    if (isMovie) return prefix + ':0';
    var se = parseSeasonEpCode((fileName || '') + ' ' + ((d && d.title) || ''));
    if (se) return prefix + ':' + se;
    return prefix + ':e' + pad2(epIdx > 0 ? epIdx : 1);
  }
  function fmtSec(s) {
    s = Math.max(0, Math.floor(s || 0));
    var h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
    var mm = (m < 10 ? '0' : '') + m, rr = (r < 10 ? '0' : '') + r;
    return h > 0 ? (h + ':' + mm + ':' + rr) : (mm + ':' + rr);
  }
  function notify(txt) {
    try {
      if (window.Lampa && Lampa.Noty && Lampa.Noty.show) Lampa.Noty.show(txt);
    } catch (e) {}
  }

  function loadQueue() {
    try {
      var raw = localStorage.getItem(QUEUE_KEY);
      if (!raw) return {};
      var parsed = JSON.parse(raw);
      return (parsed && typeof parsed === 'object') ? parsed : {};
    } catch (e) {
      return {};
    }
  }
  function saveQueue(map) {
    try {
      var keys = Object.keys(map || {});
      if (keys.length === 0) {
        localStorage.removeItem(QUEUE_KEY);
        return;
      }
      if (keys.length > MAX_QUEUE) {
        keys.sort(function(a, b) {
          return ((map[b] && map[b].pos_updated_at) || 0) - ((map[a] && map[a].pos_updated_at) || 0);
        });
        var trimmed = {};
        for (var i = 0; i < MAX_QUEUE; i++) trimmed[keys[i]] = map[keys[i]];
        map = trimmed;
      }
      localStorage.setItem(QUEUE_KEY, JSON.stringify(map));
    } catch (e) {}
  }
  function queuePayload(obj) {
    if (!obj || !obj.infohash) return;
    var q = loadQueue();
    var k = obj.infohash + ':' + (obj.is_movie ? 0 : (obj.episode_idx || 0));
    var prev = q[k];
    if (!prev || (obj.pos_updated_at || 0) >= (prev.pos_updated_at || 0)) {
      q[k] = obj;
      saveQueue(q);
    }
  }
  var flushing = false;
  function flushQueue(silent) {
    if (flushing) return;
    var q = loadQueue();
    var keys = Object.keys(q);
    if (keys.length === 0) return;
    flushing = true;
    var url = cfg.base + '/api/playback-position';
    var idx = 0;
    var sentCount = 0;
    function step() {
      if (idx >= keys.length) {
        saveQueue(q);
        flushing = false;
        if (!silent && sentCount > 0) notify('AsrX: синхронизировано ' + sentCount + ' из очереди');
        return;
      }
      var k = keys[idx++];
      var item = q[k];
      if (!item) { step(); return; }
      var qBody = {};
      for (var fk in item) {
        if (Object.prototype.hasOwnProperty.call(item, fk)) qBody[fk] = item[fk];
      }
      qBody.from_queue = true;
      fetch(url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(qBody)
      }).then(function(r) {
        if (r && (r.ok || r.status === 400 || r.status === 422)) {
          delete q[k];
          if (r.ok) sentCount++;
        }
        step();
      }).catch(function() {
        saveQueue(q);
        flushing = false;
      });
    }
    step();
  }

  function computeLampaTimelineHash(str) {
    try {
      if (window.Lampa && Lampa.Utils && typeof Lampa.Utils.hash === 'function') {
        return String(Lampa.Utils.hash(String(str || '')));
      }
    } catch (e) {}
    return '';
  }

  function loadLastMeta() {
    try {
      var raw = localStorage.getItem(LAST_META_KEY);
      if (!raw) return null;
      var parsed = JSON.parse(raw);
      if (parsed && parsed.infohash && (Date.now() - (parsed.startedAt || 0)) < 6 * 3600 * 1000) {
        return parsed;
      }
    } catch (e) {}
    return null;
  }
  function saveLastMeta(meta) {
    try {
      if (meta && meta.infohash) localStorage.setItem(LAST_META_KEY, JSON.stringify(meta));
    } catch (e) {}
  }

  var origTimelineUpdate = null;
  var origPlayerPlay = null;
  var internalTimelineInject = false;
  var knownTimelineMap = {};
  var recentCache = { byHash: {}, loadedAt: 0, loading: false };
  var lastStartedMeta = loadLastMeta();

  function refreshRecentTimelines(force) {
    var now = Date.now();
    if (recentCache.loading) return;
    if (!force && (now - recentCache.loadedAt) < 20000) return;
    recentCache.loading = true;
    fetch(cfg.base + '/api/lampa-timelines', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ infohashes: [], canonical_keys: [], recent: true })
    }).then(function(r) { return r.ok ? r.json() : null; }).then(function(data) {
      recentCache.loading = false;
      if (!data || !data.ok) return;
      recentCache.loadedAt = Date.now();
      var nextMap = {};
      if (data.by_hash && typeof data.by_hash === 'object') {
        for (var hk in data.by_hash) {
          if (Object.prototype.hasOwnProperty.call(data.by_hash, hk)) {
            nextMap[hk.toLowerCase()] = data.by_hash[hk];
          }
        }
      }
      if (Array.isArray(data.recent)) {
        for (var i = 0; i < data.recent.length; i++) {
          var it = data.recent[i];
          if (!it || !it.infohash) continue;
          var lh = String(it.infohash).toLowerCase();
          if (!nextMap[lh]) nextMap[lh] = { latest: it, episodes: [] };
        }
      }
      recentCache.byHash = nextMap;
    }).catch(function() {
      recentCache.loading = false;
    });
  }

  function lookupCachedPosition(hash, epIdx, isMovie) {
    if (!hash) return null;
    var entry = recentCache.byHash[String(hash).toLowerCase()];
    if (!entry) return null;
    var match = null;
    if (Array.isArray(entry.episodes)) {
      var wantIdx = isMovie ? 0 : (epIdx || 1);
      for (var i = 0; i < entry.episodes.length; i++) {
        var ep = entry.episodes[i];
        if (!ep) continue;
        if (ep.file_index === wantIdx || (!isMovie && ep.file_index === epIdx)) {
          match = ep;
          break;
        }
      }
    }
    if (!match && entry.latest) {
      if (isMovie || entry.latest.episode_idx === epIdx) {
        match = entry.latest;
      }
    }
    if (!match) return null;
    var pos = Math.floor(match.position_secs || 0);
    var dur = Math.floor(match.duration_secs || 0);
    var watched = !!match.watched;
    if (pos < 15 && !watched) return null;
    return { pos: pos, dur: dur, watched: watched, pct: Math.floor(match.progress_pct || 0) };
  }

  function listObjMethods(obj, re) {
    if (!obj || (typeof obj !== 'object' && typeof obj !== 'function')) return '-';
    var out = [];
    try {
      for (var k in obj) {
        if (typeof obj[k] === 'function' && (!re || re.test(k))) {
          out.push(k);
          if (out.length >= 10) break;
        }
      }
      if (out.length === 0 && Object.getOwnPropertyNames) {
        var names = Object.getOwnPropertyNames(obj);
        for (var i = 0; i < names.length; i++) {
          var nm = names[i];
          if (typeof obj[nm] === 'function' && (!re || re.test(nm))) {
            out.push(nm);
            if (out.length >= 10) break;
          }
        }
      }
    } catch (e) {}
    return out.length > 0 ? out.join(',') : 'none';
  }

  function injectAndLogLaunch(d, urlOverride, diagEvent, methodName, argsCount) {
    try {
      var obj = (d && typeof d === 'object') ? d : {};
      var url = urlOverride || obj.url || '';
      var h = extractHash(url) || (obj.hash ? String(obj.hash).toLowerCase() : '');
      if (!h || h.length < 32) return;
      var rawEp = extractIdx(url) || (typeof obj.index === 'number' ? obj.index : 0);
      var plLen = (obj.playlist && obj.playlist.length) || 0;
      var fileName = resolvePlaylistFileName(obj, url, rawEp) || obj.name || '';
      var isSeries = looksLikeSeries(obj, rawEp, plLen, fileName);
      var ep = isSeries ? (rawEp > 0 ? rawEp : 1) : 0;
      var title = obj.title || (obj.card && obj.card.title) || fileName || '';
      var canon = buildCanonicalKey(obj, !isSeries, ep, fileName);
      var tlHash = (obj.timeline && obj.timeline.hash) || computeLampaTimelineHash(fileName || title);
      lastStartedMeta = {
        infohash: h,
        epIdx: ep,
        fileName: fileName,
        title: title,
        isMovie: !isSeries,
        canonKey: canon,
        totalEps: plLen > 1 ? plLen : 0,
        startedAt: Date.now()
      };
      saveLastMeta(lastStartedMeta);
      if (tlHash) registerTimelineCandidate(tlHash, lastStartedMeta);
      var cached = lookupCachedPosition(h, ep, !isSeries);
      var injected = 0;
      if (cached && cached.pos >= 15 && (cached.dur === 0 || cached.pos < cached.dur * 0.95)) {
        injected = cached.pos;
        var pct = cached.dur > 0 ? Math.min(99, Math.max(1, Math.round((cached.pos * 100) / cached.dur))) : (cached.pct || 0);
        if (d && typeof d === 'object') {
          if (!d.timeline || typeof d.timeline !== 'object') {
            d.timeline = { hash: tlHash || computeLampaTimelineHash(title || h), time: cached.pos, duration: cached.dur, percent: pct };
          } else {
            d.timeline.time = cached.pos;
            if (cached.dur > 0) d.timeline.duration = cached.dur;
            if (pct > 0) d.timeline.percent = pct;
          }
        }
        if (tlHash) applyTimelineToLampa(tlHash, cached.pos, cached.dur, cached.watched);
      }
      var seekInfo = 'inj=' + injected + 's,has_tl=' + (tlHash ? '1' : '0');
      if (methodName) seekInfo += ',m=' + methodName;
      if (typeof argsCount === 'number') seekInfo += ',args=' + argsCount;
      postPositionObj({
        infohash: h,
        title: title,
        position_secs: 0,
        duration_secs: 0,
        episode_idx: ep,
        episode_label: isSeries ? fileName : '',
        file_name: fileName,
        total_episodes: plLen > 1 ? plLen : 0,
        is_movie: !isSeries,
        source: 'lampa_ext',
        is_exact: true,
        pos_updated_at: Date.now(),
        canonical_key: canon,
        plugin_ver: PLUGIN_VER,
        diag_event: diagEvent,
        diag_seek_info: seekInfo,
        diag_raw_ep: rawEp,
        diag_pl_len: plLen
      }, 'keepalive');
    } catch (e) {}
  }

  function installPlayerPlayHook() {
    try {
      if (!window.Lampa || !Lampa.Player || typeof Lampa.Player.play !== 'function') return false;
      if (Lampa.Player.play.__asrxFn) return true;
      origPlayerPlay = Lampa.Player.play;
      var wrappedPlay = function(d) {
        injectAndLogLaunch(d, '', 'play_hook', 'Player.play', arguments.length);
        return origPlayerPlay.apply(this, arguments);
      };
      wrappedPlay.__asrxFn = true;
      Lampa.Player.play = wrappedPlay;
      return true;
    } catch (e) {
      return false;
    }
  }

  function installAndroidBridgeHook() {
    try {
      if (!window.Lampa || !Lampa.Android) return false;
      var methods = ['openPlayer', 'openTorrent', 'play', 'open'];
      var hookedAny = false;
      for (var i = 0; i < methods.length; i++) {
        (function(mName) {
          var orig = Lampa.Android[mName];
          if (typeof orig !== 'function') return;
          if (orig.__asrxFn) { hookedAny = true; return; }
          var wrapped = function() {
            try {
              var foundUrl = '';
              var foundObj = null;
              for (var a = 0; a < arguments.length; a++) {
                var arg = arguments[a];
                if (!foundUrl && typeof arg === 'string' && extractHash(arg)) foundUrl = arg;
                else if (!foundObj && arg && typeof arg === 'object') foundObj = arg;
              }
              injectAndLogLaunch(foundObj, foundUrl, 'android_hook', 'Android.' + mName, arguments.length);
            } catch (e) {}
            return orig.apply(this, arguments);
          };
          wrapped.__asrxFn = true;
          Lampa.Android[mName] = wrapped;
          hookedAny = true;
        })(methods[i]);
      }
      return hookedAny;
    } catch (e) {
      return false;
    }
  }

  function registerTimelineCandidate(tlHash, meta) {
    if (!tlHash || !meta || !meta.infohash) return;
    knownTimelineMap[String(tlHash)] = meta;
    var keys = Object.keys(knownTimelineMap);
    if (keys.length > 400) {
      delete knownTimelineMap[keys[0]];
    }
  }

  function applyTimelineToLampa(tlHash, posSecs, durSecs, watched) {
    if (!tlHash || !window.Lampa || !Lampa.Timeline) return;
    var pos = Math.max(0, Math.floor(posSecs || 0));
    var dur = Math.max(0, Math.floor(durSecs || 0));
    if (!watched && pos < 15) return;
    var pct = watched ? 100 : (dur > 0 ? Math.min(99, Math.max(1, Math.round((pos * 100) / dur))) : 0);
    try {
      var cur = typeof Lampa.Timeline.read === 'function' ? Lampa.Timeline.read(tlHash) : null;
      var curTime = (cur && typeof cur.time === 'number') ? cur.time : 0;
      var curPct = (cur && typeof cur.percent === 'number') ? cur.percent : 0;
      if (!watched && Math.abs(curTime - pos) < 6 && Math.abs(curPct - pct) < 2) return;
      if (watched && curPct >= 95) return;
      var payload = {
        hash: tlHash,
        time: watched && dur > 0 ? dur : pos,
        duration: dur,
        percent: pct
      };
      internalTimelineInject = true;
      try {
        if (origTimelineUpdate) {
          origTimelineUpdate.call(Lampa.Timeline, payload);
        } else if (typeof Lampa.Timeline.update === 'function') {
          Lampa.Timeline.update(payload);
        }
        if (watched && Lampa.Storage && typeof Lampa.Storage.cache === 'function') {
          try {
            var fv = Lampa.Storage.cache('file_view', 10000, {});
            if (fv && typeof fv === 'object') {
              fv[tlHash] = Date.now();
              Lampa.Storage.set('file_view', fv);
            }
          } catch (e2) {}
        }
      } finally {
        internalTimelineInject = false;
      }
    } catch (e) {}
  }

  function hydratePlaylistItems(infohash, playlist, card) {
    if (!infohash && !card) return;
    var canonPref = canonicalPrefixFromCard(card);
    var body = {
      infohashes: infohash ? [infohash] : [],
      canonical_keys: canonPref ? [canonPref] : [],
      recent: false
    };
    fetch(cfg.base + '/api/lampa-timelines', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body)
    }).then(function(r) { return r.ok ? r.json() : null; }).then(function(data) {
      if (!data || !data.ok) return;
      var hEntry = infohash && data.by_hash ? data.by_hash[infohash.toLowerCase()] : null;
      var cItems = canonPref && data.by_canonical ? (data.by_canonical[canonPref] || []) : [];
      var epByIdx = {};
      if (hEntry && Array.isArray(hEntry.episodes)) {
        for (var i = 0; i < hEntry.episodes.length; i++) {
          epByIdx[hEntry.episodes[i].file_index] = hEntry.episodes[i];
        }
      }
      var canonByCode = {};
      for (var j = 0; j < cItems.length; j++) {
        var ck = String(cItems[j].canonical_key || '');
        var tail = ck.split(':').pop();
        if (tail && !canonByCode[tail]) canonByCode[tail] = cItems[j];
      }

      var list = Array.isArray(playlist) ? playlist : [];
      for (var idx = 0; idx < list.length; idx++) {
        var item = list[idx] || {};
        var itemUrl = item.url || '';
        var itemHash = extractHash(itemUrl) || infohash;
        var rawEp = extractIdx(itemUrl) || (typeof item.id === 'number' ? item.id : (idx + 1));
        var itemTitle = item.title || item.name || item.path || '';
        var tlHash = (item.timeline && item.timeline.hash)
          || computeLampaTimelineHash(itemTitle)
          || computeLampaTimelineHash(item.path || '');
        var seCode = parseSeasonEpCode(itemTitle);
        var isMov = list.length <= 1 && !seCode && rawEp <= 1;
        var fullCanon = canonPref ? (isMov ? (canonPref + ':0') : (seCode ? (canonPref + ':' + seCode) : (canonPref + ':e' + pad2(rawEp)))) : '';
        if (tlHash && itemHash) {
          registerTimelineCandidate(tlHash, {
            infohash: itemHash,
            epIdx: isMov ? 0 : rawEp,
            fileName: itemTitle,
            title: (card && card.title) || itemTitle,
            isMovie: isMov,
            canonKey: fullCanon,
            totalEps: list.length > 1 ? list.length : 0
          });
        }
        var match = epByIdx[isMov ? 0 : rawEp] || epByIdx[rawEp] || null;
        if (!match && isMov && hEntry && hEntry.latest) match = hEntry.latest;
        if (!match && seCode && canonByCode[seCode]) match = canonByCode[seCode];
        if (!match && isMov && canonByCode['0']) match = canonByCode['0'];
        if (match && tlHash) {
          applyTimelineToLampa(tlHash, match.position_secs, match.duration_secs, !!match.watched);
        }
      }
    }).catch(function(){});
  }

  function installTimelineHook() {
    if (!window.Lampa || !Lampa.Timeline || typeof Lampa.Timeline.update !== 'function') return false;
    if (Lampa.Timeline.__asrxWrapped) return true;
    origTimelineUpdate = Lampa.Timeline.update;
    Lampa.Timeline.update = function(data) {
      var res = origTimelineUpdate.apply(this, arguments);
      if (internalTimelineInject || !data || !data.hash) return res;
      try {
        var pos = Math.floor(data.time || 0);
        var dur = Math.floor(data.duration || 0);
        var pct = Math.floor(data.percent || 0);
        var hKey = String(data.hash);
        var meta = knownTimelineMap[hKey] || null;
        if (!meta && lastStartedMeta && (Date.now() - lastStartedMeta.startedAt) < 6 * 3600 * 1000) {
          meta = lastStartedMeta;
        }
        if (meta && meta.infohash && (pos >= 10 || pct >= 90)) {
          if (pct >= 90 && dur > 0 && pos < dur * 0.9) pos = Math.floor(dur * 0.95);
          postPositionObj({
            infohash: meta.infohash,
            title: meta.title || '',
            position_secs: pos,
            duration_secs: dur,
            episode_idx: meta.isMovie ? 0 : (meta.epIdx || 0),
            episode_label: meta.isMovie ? '' : (meta.fileName || ''),
            file_name: meta.fileName || '',
            total_episodes: meta.totalEps || 0,
            is_movie: !!meta.isMovie,
            source: 'lampa_ext',
            is_exact: true,
            pos_updated_at: Date.now(),
            canonical_key: meta.canonKey || '',
            plugin_ver: PLUGIN_VER,
            diag_event: 'timeline_update',
            diag_raw_ep: meta.epIdx || 0,
            diag_pl_len: meta.totalEps || 0
          }, false);
        }
      } catch (e) {}
      return res;
    };
    Lampa.Timeline.__asrxWrapped = true;
    return true;
  }

  var lastSent = 0;
  var resumeDone = false;
  var playerReady = false;
  var pendingSeek = null;
  var pendingSeekTimer = null;
  var pendingSeekBusy = false;
  var seekFailGuard = { hash: '', ep: 0, target: 0, until: 0 };
  var lastPauseSig = { key: '', at: 0 };
  var pollTimer = null;
  var active = { hash: '', title: '', ep: 0, epLabel: '', fileName: '', pos: 0, dur: 0, lastGoodPos: 0, lastGoodAt: 0, isMovie: false, rawEp: 0, plLen: 0, canon: '' };

  function clearPendingSeekTimer() {
    pendingSeekBusy = false;
    if (pendingSeekTimer) {
      clearTimeout(pendingSeekTimer);
      pendingSeekTimer = null;
    }
  }

  function recordGoodPos(pos) {
    if (typeof pos === 'number' && isFinite(pos) && pos > 0) {
      active.pos = pos;
      active.lastGoodPos = pos;
      active.lastGoodAt = Date.now();
    }
  }

  function sendDiagPing() {
    try {
      var st = (window.Lampa && Lampa.Storage && typeof Lampa.Storage.get === 'function') ? Lampa.Storage : null;
      var plat = (window.Lampa && Lampa.Platform && typeof Lampa.Platform.get === 'function') ? String(Lampa.Platform.get() || '') : '';
      var player = st ? String(st.get('player', '') || '') : '';
      var pa = st ? String(st.get('player_android', '') || '') : '';
      var pi = st ? String(st.get('player_iptv', '') || '') : '';
      var pin = st ? String(st.get('player_inner', '') || '') : '';
      var pnw = st ? String(st.get('player_nw', '') || '') : '';
      var pt = st ? String(st.get('player_torrent', '') || '') : '';
      var linkMode = st ? String(st.get('torrserver_use_link', '') || '') : '';
      installPlayerPlayHook();
      installAndroidBridgeHook();
      var methodRe = /play|open|torrent|start|launch|intent|video/i;
      var hp = (window.Lampa && Lampa.Player && typeof Lampa.Player.play === 'function') ? '1' : '0';
      var wp = (window.Lampa && Lampa.Player && Lampa.Player.play && Lampa.Player.play.__asrxFn) ? '1' : '0';
      var wt = (window.Lampa && Lampa.Timeline && Lampa.Timeline.__asrxWrapped) ? '1' : '0';
      var ha = listObjMethods(window.Lampa && Lampa.Android, methodRe);
      var wa = listObjMethods(window.Android, methodRe);
      var ht = listObjMethods(window.Lampa && Lampa.Torserver, methodRe);
      var url = cfg.base + '/api/lampa-ping?v=' + encodeURIComponent(PLUGIN_VER)
        + '&plat=' + encodeURIComponent(plat)
        + '&player=' + encodeURIComponent(player)
        + '&pa=' + encodeURIComponent(pa)
        + '&pi=' + encodeURIComponent(pi)
        + '&pin=' + encodeURIComponent(pin)
        + '&pnw=' + encodeURIComponent(pnw)
        + '&pt=' + encodeURIComponent(pt)
        + '&link=' + encodeURIComponent(linkMode)
        + '&hp=' + hp + '&wp=' + wp + '&wt=' + wt
        + '&ha=' + encodeURIComponent(ha)
        + '&wa=' + encodeURIComponent(wa)
        + '&ht=' + encodeURIComponent(ht);
      fetch(url, { method: 'GET' }).catch(function(){});
    } catch (e) {}
  }

  function getAvplayState() {
    try {
      if (window.webapis && webapis.avplay && typeof webapis.avplay.getState === 'function') {
        return String(webapis.avplay.getState() || '');
      }
    } catch (e) {}
    return '';
  }

  function readPlayerClock() {
    var pos = 0, dur = 0, ready = false, engine = 'none';
    try {
      var el = document.querySelector('video');
      if (el) {
        engine = 'html5';
        if ((el.readyState || 0) >= 1) ready = true;
        if (typeof el.currentTime === 'number' && isFinite(el.currentTime) && el.currentTime > 0) pos = el.currentTime;
        if (typeof el.duration === 'number' && isFinite(el.duration) && el.duration > 0) dur = el.duration;
      }
    } catch (e) {}
    try {
      var avState = getAvplayState();
      if (avState) {
        if (engine === 'none') engine = 'avplay:' + avState;
        if (avState === 'READY' || avState === 'PLAYING' || avState === 'PAUSED') ready = true;
        if (pos <= 0 && typeof webapis.avplay.getCurrentTime === 'function') {
          var ms = webapis.avplay.getCurrentTime();
          if (typeof ms === 'number' && isFinite(ms) && ms > 0) pos = ms / 1000;
        }
        if (dur <= 0 && typeof webapis.avplay.getDuration === 'function') {
          var dms = webapis.avplay.getDuration();
          if (typeof dms === 'number' && isFinite(dms) && dms > 0) dur = dms / 1000;
        }
      }
    } catch (e) {}
    try {
      if (window.Lampa && Lampa.PlayerVideo && typeof Lampa.PlayerVideo.video === 'function') {
        var pv = Lampa.PlayerVideo.video();
        if (pv) {
          if ((pv.readyState || 0) >= 1) ready = true;
          if (pos <= 0 && typeof pv.currentTime === 'number' && isFinite(pv.currentTime) && pv.currentTime > 0) pos = pv.currentTime;
          if (dur <= 0 && typeof pv.duration === 'number' && isFinite(pv.duration) && pv.duration > 0) dur = pv.duration;
        }
      }
    } catch (e) {}
    if (playerReady) ready = true;
    return { pos: pos, dur: dur, ready: ready, engine: engine };
  }

  function syncPlayerClock() {
    var cl = readPlayerClock();
    if (cl.pos > 0) recordGoodPos(cl.pos);
    if (cl.dur > 0) active.dur = cl.dur;
    return cl;
  }

  function attemptPendingSeek() {
    var ps = pendingSeek;
    if (!ps || ps.hash !== active.hash || ps.done) return;
    if (pendingSeekTimer || pendingSeekBusy) return;
    var cl = syncPlayerClock();
    var target = ps.sec;
    var now = Date.now();
    var avStateNow = getAvplayState();
    // If already near/past target, confirm success and notify once
    if (cl.pos >= Math.max(5, target - 18)) {
      ps.done = true;
      pendingSeek = null;
      seekFailGuard = { hash: '', ep: 0, target: 0, until: 0 };
      clearPendingSeekTimer();
      var suffix = ps.fromDev ? ' (' + ps.fromDev + ')' : (ps.fromCanon ? ' (другой релиз)' : '');
      notify('AsrX: продолжено с ' + fmtSec(target) + suffix);
      send(true, 'seek_ok', false);
      return;
    }
    if (ps.triesLeft <= 0 || now > (ps.maxWaitAt || (ps.startedAt + 45000))) {
      var failInfo = String(cl.engine || 'none') + ',av=' + String(avStateNow || '-') + ',pos=' + Math.floor(cl.pos || 0) + ',target=' + Math.floor(target || 0) + ',tries=' + String(ps.attempts || 0);
      seekFailGuard = { hash: active.hash, ep: active.ep, target: target, until: now + 60000 };
      pendingSeek = null;
      clearPendingSeekTimer();
      send(true, 'seek_fail', false, failInfo);
      return;
    }
    var elapsedSinceStart = now - (ps.startedAt || 0);
    // On Samsung Tizen 9.0, avplay stays IDLE with pos=0/dur=0 while buffering:
    // wait without burning seek retries until playback actually reports progress or state leaves IDLE.
    var avStillIdle = (avStateNow === 'IDLE' || avStateNow === 'NONE') && cl.pos <= 0 && cl.dur <= 0;
    var canAttempt = !avStillIdle && (cl.ready || cl.pos > 0 || cl.dur > target + 5 || elapsedSinceStart >= 3500);
    if (!canAttempt) {
      pendingSeekTimer = setTimeout(function() {
        pendingSeekTimer = null;
        attemptPendingSeek();
      }, 900);
      return;
    }
    ps.triesLeft--;
    ps.attempts = (ps.attempts || 0) + 1;
    pendingSeekBusy = true;
    try {
      var usedDirectAvplay = false;
      if (ps.attemptedTo && window.webapis && webapis.avplay && typeof webapis.avplay.seekTo === 'function') {
        if (avStateNow === 'PLAYING' || avStateNow === 'READY' || avStateNow === 'PAUSED') {
          webapis.avplay.seekTo(Math.floor(target * 1000), function(){}, function(){});
          usedDirectAvplay = true;
        }
      }
      if (!usedDirectAvplay && window.Lampa && Lampa.PlayerVideo && typeof Lampa.PlayerVideo.to === 'function') {
        Lampa.PlayerVideo.to(target);
        ps.attemptedTo = true;
      } else if (!usedDirectAvplay) {
        var el = document.querySelector('video');
        if (el && (el.readyState || 0) >= 1) {
          el.currentTime = target;
          ps.attemptedTo = true;
        }
      }
    } catch (e) {}
    finally {
      pendingSeekBusy = false;
    }
    pendingSeekTimer = setTimeout(function() {
      pendingSeekTimer = null;
      if (!pendingSeek || pendingSeek.hash !== active.hash || pendingSeek.done) return;
      var verify = syncPlayerClock();
      if (verify.pos >= Math.max(5, target - 18)) {
        pendingSeek.done = true;
        pendingSeek = null;
        seekFailGuard = { hash: '', ep: 0, target: 0, until: 0 };
        var suffix2 = ps.fromDev ? ' (' + ps.fromDev + ')' : (ps.fromCanon ? ' (другой релиз)' : '');
        notify('AsrX: продолжено с ' + fmtSec(target) + suffix2);
        send(true, 'seek_ok', false);
      } else {
        attemptPendingSeek();
      }
    }, 1500);
  }

  function resolvePlaylistFileName(d, url, rawEp) {
    var direct = (d && d.playlist_item && (d.playlist_item.title || d.playlist_item.name || d.playlist_item.path)) || '';
    if (direct) return direct;
    var plArr = (d && Array.isArray(d.playlist)) ? d.playlist : [];
    for (var i = 0; i < plArr.length; i++) {
      var it = plArr[i];
      if (!it) continue;
      if ((url && it.url === url) || (rawEp > 0 && extractIdx(it.url || '') === rawEp)) {
        return it.title || it.name || it.path || '';
      }
    }
    if (rawEp > 0 && plArr[rawEp - 1]) {
      return plArr[rawEp - 1].title || plArr[rawEp - 1].name || '';
    }
    return '';
  }

  function postPositionObj(obj, useBeacon) {
    var payload = JSON.stringify(obj);
    var url = cfg.base + '/api/playback-position';
    var forceFetchKeepalive = (useBeacon === 'keepalive');
    try {
      if (!forceFetchKeepalive && useBeacon && navigator && typeof navigator.sendBeacon === 'function') {
        var blob = new Blob([payload], { type: 'application/json' });
        if (navigator.sendBeacon(url, blob)) return;
      }
      fetch(url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        keepalive: !!(useBeacon || forceFetchKeepalive),
        body: payload
      }).then(function(r) {
        if (!r || !r.ok) queuePayload(obj);
      }).catch(function() {
        queuePayload(obj);
      });
    } catch (e) {
      queuePayload(obj);
    }
  }

  function send(force, evName, useBeacon, seekInfo) {
    if (!active.hash) return;
    var now = Date.now();
    var isTeardown = (evName === 'destroy' || evName === 'visibilitychange' || evName === 'pagehide');
    var isPassiveTick = (evName === 'pv_time' || evName === 'timeupdate' || evName === 'poll');
    var prevGood = active.lastGoodPos || 0;
    var prevGoodAt = active.lastGoodAt || 0;
    var posGuarded = 0;
    if (evName !== 'start') syncPlayerClock();
    if (isTeardown && prevGood >= 15 && (now - prevGoodAt) < 25000 && (active.pos <= 1 || active.pos < prevGood - 15)) {
      active.pos = prevGood;
      posGuarded = 1;
    }
    var posInt = Math.floor(active.pos || 0);
    var durInt = Math.floor(active.dur || 0);
    if (evName === 'ended' && durInt >= 30 && posInt < durInt - 5) posInt = durInt;
    if (evName !== 'start' && evName !== 'seek_fail' && posInt < 1 && evName !== 'ended') return;
    // Do not overwrite saved progress while auto-resume seek is still in progress.
    if (isPassiveTick && pendingSeek && !pendingSeek.done && pendingSeek.hash === active.hash) return;
    // After seek_fail, protect existing deeper progress during initial playback from 00:00.
    if (seekFailGuard.hash === active.hash && seekFailGuard.ep === active.ep && now < seekFailGuard.until) {
      var minGuard = Math.max(60, seekFailGuard.target - 30);
      if ((isPassiveTick || (evName === 'destroy' && posInt < 45)) && posInt < minGuard) return;
    }
    if (evName === 'seeked' || evName === 'pv_seeked') {
      seekFailGuard = { hash: '', ep: 0, target: 0, until: 0 };
    }
    if (evName === 'pause' || evName === 'pv_pause') {
      var pKey = active.hash + '|' + active.ep + '|' + posInt;
      if (lastPauseSig.key === pKey && (now - lastPauseSig.at) < 3000) return;
      lastPauseSig = { key: pKey, at: now };
    }
    if (!force && now - lastSent < 10000) return;
    lastSent = now;
    var payloadObj = {
      infohash: active.hash,
      title: active.title,
      position_secs: posInt,
      duration_secs: durInt,
      episode_idx: active.isMovie ? 0 : (active.ep || 0),
      episode_label: active.isMovie ? '' : (active.epLabel || ''),
      file_name: active.fileName || '',
      total_episodes: active.plLen > 1 ? active.plLen : 0,
      is_movie: !!active.isMovie,
      source: 'lampa',
      is_exact: true,
      pos_updated_at: now,
      canonical_key: active.canon || '',
      plugin_ver: PLUGIN_VER,
      diag_event: evName || 'timeupdate',
      diag_pos_guarded: posGuarded,
      diag_raw_ep: active.rawEp || 0,
      diag_pl_len: active.plLen || 0
    };
    if (seekInfo) payloadObj.diag_seek_info = String(seekInfo);
    postPositionObj(payloadObj, useBeacon);
  }

  function pullAndResume(hash, fileIdx, isMovie, canonKey, tlHash) {
    if (!hash) return;
    try {
      var q = cfg.base + '/api/playback-position?infohash=' + encodeURIComponent(hash)
        + '&file_index=' + encodeURIComponent(isMovie ? 0 : (fileIdx || 0));
      if (canonKey) q += '&canonical_key=' + encodeURIComponent(canonKey);
      fetch(q, { method: 'GET' }).then(function(r){ return r.ok ? r.json() : null; }).then(function(data){
        if (!data || !data.ok || !data.auto_resume || resumeDone) return;
        if (active.hash !== hash) return;
        var pos = 0, dur = 0, dev = '', fromCanon = false;
        if (data.matched_episode && data.matched_episode.position_secs >= 15) {
          pos = data.matched_episode.position_secs;
          dur = data.matched_episode.duration_secs || 0;
          dev = data.matched_episode.last_device || '';
        } else if (data.latest && data.latest.position_secs >= 15) {
          var sameScope = isMovie || (data.latest.episode_idx === (fileIdx || 0));
          if (sameScope) {
            pos = data.latest.position_secs;
            dur = data.latest.duration_secs || 0;
            dev = data.latest.last_device || '';
          }
        }
        if (pos < 15 && data.canonical_fallback && data.canonical_fallback.position_secs >= 15) {
          pos = data.canonical_fallback.position_secs;
          dur = data.canonical_fallback.duration_secs || 0;
          dev = data.canonical_fallback.last_device || '';
          fromCanon = true;
        }
        if (pos >= 15 && (dur === 0 || pos < dur * 0.95) && (active.pos || 0) < 10) {
          resumeDone = true;
          if (tlHash) applyTimelineToLampa(tlHash, pos, dur, false);
          clearPendingSeekTimer();
          pendingSeek = {
            hash: hash,
            sec: pos,
            triesLeft: 12,
            attempts: 0,
            fromDev: dev,
            fromCanon: fromCanon,
            startedAt: Date.now(),
            maxWaitAt: Date.now() + 45000,
            attemptedTo: false,
            done: false
          };
          attemptPendingSeek();
        }
      }).catch(function(){});
    } catch (e) {}
  }

  function registerSettingsPanel() {
    try {
      if (!window.Lampa || !Lampa.SettingsApi || Lampa.SettingsApi.__asrxAdded) return;
      Lampa.SettingsApi.__asrxAdded = true;
      Lampa.SettingsApi.addComponent({
        component: 'asrx_sync',
        name: 'AsrX Sync',
        icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 12a9 9 0 0 1-15 6.7L3 16"/><path d="M3 12a9 9 0 0 1 15-6.7L21 8"/></svg>'
      });
      Lampa.SettingsApi.addParam({
        component: 'asrx_sync',
        param: { name: 'asrx_info', type: 'title' },
        field: { name: 'Плагин v' + PLUGIN_VER + ' · Сервер: ' + cfg.base }
      });
      Lampa.SettingsApi.addParam({
        component: 'asrx_sync',
        param: { name: 'asrx_set_torr', type: 'button' },
        field: {
          name: 'Установить TorrServer = AsrX (:8091)',
          description: 'Автоматически пропишет ' + cfg.base + ' для синхронизации /viewed и фильтров'
        },
        onChange: function() {
          if (Lampa.Storage) {
            Lampa.Storage.set('torrserver_url', cfg.base);
            Lampa.Storage.set('torrserver_use_link', 'one');
            notify('TorrServer обновлён: ' + cfg.base);
          }
        }
      });
      Lampa.SettingsApi.addParam({
        component: 'asrx_sync',
        param: { name: 'asrx_flush_now', type: 'button' },
        field: {
          name: 'Отправить локальную очередь сейчас',
          description: 'Ожидает отправки: ' + Object.keys(loadQueue()).length
        },
        onChange: function() {
          flushQueue(false);
        }
      });
    } catch (e) {}
  }

  function bindPageLifecycle() {
    try {
      document.addEventListener('visibilitychange', function() {
        if (document.visibilityState === 'hidden' && active.hash) {
          send(true, 'visibilitychange', true);
        } else if (document.visibilityState === 'visible') {
          installPlayerPlayHook();
          installAndroidBridgeHook();
          flushQueue(true);
          refreshRecentTimelines(false);
        }
      });
      window.addEventListener('pagehide', function() {
        if (active.hash) send(true, 'pagehide', true);
      });
      window.addEventListener('online', function() { flushQueue(true); refreshRecentTimelines(false); });
      window.addEventListener('focus', function() {
        installPlayerPlayHook();
        installAndroidBridgeHook();
        flushQueue(true);
        refreshRecentTimelines(false);
      });
    } catch (e) {}
  }

  function onTimeUpdatePayload(d, evLabel) {
    if (d) {
      var cur = (typeof d.current === 'number') ? d.current : (typeof d.currentTime === 'number' ? d.currentTime : -1);
      var dur = (typeof d.duration === 'number') ? d.duration : -1;
      if (cur > 0) recordGoodPos(cur);
      if (dur > 0) active.dur = dur;
    }
    if (!playerReady) {
      playerReady = true;
      if (pendingSeek && !pendingSeek.done) attemptPendingSeek();
    }
    send(false, evLabel || 'timeupdate', false);
  }

  function hookPlayerVideoEvents() {
    try {
      if (!window.Lampa || !Lampa.PlayerVideo || !Lampa.PlayerVideo.listener) return;
      if (Lampa.PlayerVideo.listener.__asrxPvHooked) return;
      Lampa.PlayerVideo.listener.__asrxPvHooked = true;
      var markReadyAndSeek = function() {
        playerReady = true;
        if (pendingSeek && !pendingSeek.done) attemptPendingSeek();
      };
      Lampa.PlayerVideo.listener.follow('canplay', markReadyAndSeek);
      Lampa.PlayerVideo.listener.follow('loadeddata', markReadyAndSeek);
      Lampa.PlayerVideo.listener.follow('play', markReadyAndSeek);
      Lampa.PlayerVideo.listener.follow('playing', markReadyAndSeek);
      Lampa.PlayerVideo.listener.follow('timeupdate', function(d) { onTimeUpdatePayload(d, 'pv_time'); });
      Lampa.PlayerVideo.listener.follow('pause', function() { send(true, 'pv_pause', false); });
      Lampa.PlayerVideo.listener.follow('seeked', function() { send(true, 'pv_seeked', false); });
      Lampa.PlayerVideo.listener.follow('ended', function() { send(true, 'pv_ended', false); });
    } catch (e) {}
  }

  function stopPollTimer() {
    if (pollTimer) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
  }

  function startPollTimer() {
    stopPollTimer();
    pollTimer = setInterval(function() {
      if (!active.hash) { stopPollTimer(); return; }
      var cl = syncPlayerClock();
      if (cl.ready && pendingSeek && !pendingSeek.done) attemptPendingSeek();
      if (active.pos >= 5 && (Date.now() - lastSent) >= 10000) {
        send(false, 'poll', false);
      }
    }, 8000);
  }

  function hook() {
    if (!window.Lampa || !Lampa.Player || !Lampa.Player.listener) return false;
    installTimelineHook();
    installPlayerPlayHook();
    installAndroidBridgeHook();
    registerSettingsPanel();
    hookPlayerVideoEvents();
    refreshRecentTimelines(false);

    if (Lampa.Listener && typeof Lampa.Listener.follow === 'function' && !Lampa.Listener.__asrxHooked) {
      Lampa.Listener.__asrxHooked = true;
      try {
        Lampa.Listener.follow('torrent', function(ev) {
          installPlayerPlayHook();
          installAndroidBridgeHook();
          if (!ev || !ev.data) return;
          var h = ev.data.hash || extractHash(ev.data.url || '');
          var items = ev.data.results || ev.data.files || ev.data.playlist || [];
          if (h || (ev.data.movie)) {
            hydratePlaylistItems(h, items, ev.data.movie || ev.data.card || null);
          }
        });
      } catch (e) {}
      try {
        Lampa.Listener.follow('torrent_file', function(ev) {
          installPlayerPlayHook();
          installAndroidBridgeHook();
          if (!ev) return;
          var el = ev.element || ev.data || ev.item || null;
          if (!el || typeof el !== 'object') return;
          var tp = ev.type || '';
          if (tp && tp !== 'click' && tp !== 'enter' && tp !== 'open' && tp !== 'play') return;
          var u = el.url || el.link || '';
          if (extractHash(u)) injectAndLogLaunch(el, u, 'torrent_file', 'ev:' + (tp || 'open'), 1);
        });
      } catch (e) {}
    }

    Lampa.Player.listener.follow('start', function(d) {
      installTimelineHook();
      hookPlayerVideoEvents();
      var url = (d && d.url) || '';
      active.hash = extractHash(url);
      var rawEp = extractIdx(url);
      var plLen = (d && d.playlist && d.playlist.length) || 0;
      var fileName = resolvePlaylistFileName(d, url, rawEp);
      var isSeries = looksLikeSeries(d, rawEp, plLen, fileName);
      active.rawEp = rawEp;
      active.plLen = plLen;
      active.isMovie = !isSeries;
      active.ep = isSeries ? (rawEp > 0 ? rawEp : 1) : 0;
      active.title = (d && (d.title || (d.card && d.card.title))) || '';
      active.epLabel = isSeries ? fileName : '';
      active.fileName = fileName;
      active.canon = buildCanonicalKey(d, active.isMovie, active.ep, fileName);
      active.pos = 0;
      active.dur = 0;
      active.lastGoodPos = 0;
      active.lastGoodAt = 0;
      resumeDone = false;
      playerReady = false;
      clearPendingSeekTimer();
      pendingSeek = null;
      seekFailGuard = { hash: '', ep: 0, target: 0, until: 0 };
      lastPauseSig = { key: '', at: 0 };

      var tlHash = (d && d.timeline && d.timeline.hash)
        || computeLampaTimelineHash(fileName || active.title);
      lastStartedMeta = {
        infohash: active.hash,
        epIdx: active.ep,
        fileName: fileName,
        title: active.title,
        isMovie: active.isMovie,
        canonKey: active.canon,
        totalEps: plLen > 1 ? plLen : 0,
        startedAt: Date.now()
      };
      saveLastMeta(lastStartedMeta);
      if (tlHash && active.hash) registerTimelineCandidate(tlHash, lastStartedMeta);

      flushQueue(true);
      if (d && d.playlist && d.playlist.length > 0) {
        hydratePlaylistItems(active.hash, d.playlist, d.card || null);
      }
      startPollTimer();
      pullAndResume(active.hash, active.ep, active.isMovie, active.canon, tlHash);
      send(true, 'start', false);
    });
    Lampa.Player.listener.follow('external', function(d) {
      if (!d) return;
      installTimelineHook();
      var url = d.url || '';
      var h = extractHash(url) || active.hash || (lastStartedMeta && lastStartedMeta.infohash) || '';
      if (!h) return;
      var rawEp = extractIdx(url) || active.rawEp || 0;
      var plLen = (d.playlist && d.playlist.length) || active.plLen || 0;
      var fileName = resolvePlaylistFileName(d, url, rawEp) || active.fileName || '';
      var isSeries = looksLikeSeries(d, rawEp, plLen, fileName);
      var ep = isSeries ? (rawEp > 0 ? rawEp : 1) : 0;
      var title = d.title || (d.card && d.card.title) || active.title || '';
      var canon = buildCanonicalKey(d, !isSeries, ep, fileName) || active.canon || '';
      lastStartedMeta = {
        infohash: h,
        epIdx: ep,
        fileName: fileName,
        title: title,
        isMovie: !isSeries,
        canonKey: canon,
        totalEps: plLen > 1 ? plLen : (active.plLen > 1 ? active.plLen : 0),
        startedAt: Date.now()
      };
      saveLastMeta(lastStartedMeta);
      var tlHash = (d.timeline && d.timeline.hash) || computeLampaTimelineHash(fileName || title);
      if (tlHash) registerTimelineCandidate(tlHash, lastStartedMeta);
      postPositionObj({
        infohash: h,
        title: title,
        position_secs: 0,
        duration_secs: 0,
        episode_idx: !isSeries ? 0 : ep,
        episode_label: !isSeries ? '' : fileName,
        file_name: fileName,
        total_episodes: lastStartedMeta.totalEps,
        is_movie: !isSeries,
        source: 'lampa_ext',
        is_exact: true,
        pos_updated_at: Date.now(),
        canonical_key: canon,
        plugin_ver: PLUGIN_VER,
        diag_event: 'external',
        diag_raw_ep: rawEp,
        diag_pl_len: plLen
      }, 'keepalive');
    });
    Lampa.Player.listener.follow('timeupdate', function(d) { onTimeUpdatePayload(d, 'timeupdate'); });
    Lampa.Player.listener.follow('pause', function() { send(true, 'pause', false); });
    Lampa.Player.listener.follow('seeked', function() { send(true, 'seeked', false); });
    Lampa.Player.listener.follow('ended', function() { send(true, 'ended', false); });
    Lampa.Player.listener.follow('destroy', function() {
      stopPollTimer();
      clearPendingSeekTimer();
      pendingSeek = null;
      send(true, 'destroy', true);
      active.hash = '';
      active.canon = '';
      active.pos = 0;
      active.lastGoodPos = 0;
      active.lastGoodAt = 0;
      seekFailGuard = { hash: '', ep: 0, target: 0, until: 0 };
      resumeDone = false;
      playerReady = false;
    });
    return true;
  }

  bindPageLifecycle();
  setTimeout(sendDiagPing, 800);
  setTimeout(function() { refreshRecentTimelines(true); }, 1200);
  setTimeout(function() { flushQueue(true); }, 1500);
  setInterval(function() {
    installPlayerPlayHook();
    installAndroidBridgeHook();
    flushQueue(true);
  }, 45000);
  if (!hook()) {
    var tries = 0;
    var t = setInterval(function(){ tries++; if (hook() || tries > 40) clearInterval(t); }, 500);
  }
})();
"#;

pub fn build_lampa_sync_js(meta_json: &serde_json::Value) -> String {
    LAMPA_SYNC_JS_TEMPLATE.replace("__ASRX_CFG__", &meta_json.to_string())
}

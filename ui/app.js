(() => {
  "use strict";

  // ------------------------------------------------------------------
  // Rust IPC Bridge
  // ------------------------------------------------------------------
  let reqSeq = 0;
  const pending = new Map();

  window.__onRustResponse = (msg) => {
    const entry = pending.get(msg.id);
    if (!entry) return;
    pending.delete(msg.id);
    if (msg.ok) {
      entry.resolve(msg.data);
    } else {
      entry.reject(new Error(msg.data?.error || "Unknown error"));
    }
  };

  window.__onRustEvent = (msg) => {
    if (msg.event === "extract_progress") {
      handleExtractProgress(msg.data);
    }
  };

  function invoke(cmd, payload = {}) {
    return new Promise((resolve, reject) => {
      const id = `r_${++reqSeq}`;
      pending.set(id, { resolve, reject });
      window.ipc.postMessage(JSON.stringify({ id, cmd, payload }));
    });
  }

  // ------------------------------------------------------------------
  // State
  // ------------------------------------------------------------------
  const state = {
    results: [],
    activeIndex: -1,
    detail: null,
    selectedEpIds: new Set(),
    format: "ass",
    outputMode: "zip",
    extracting: false,
    lastOutputPath: "",
    defaultOutputDir: "",
    hasSessdata: false,
  };

  // ------------------------------------------------------------------
  // DOM Refs
  // ------------------------------------------------------------------
  const $ = (id) => document.getElementById(id);

  const searchForm = $("search-form");
  const searchInput = $("search-input");
  const searchBtn = $("search-btn");
  const resultsList = $("results-list");
  const resultCount = $("result-count");

  const stageEmpty = $("stage-empty");
  const stageLoading = $("stage-loading");
  const stageLoadingText = $("stage-loading-text");
  const stageDetail = $("stage-detail");

  const heroBackdrop = $("hero-backdrop");
  const detailCover = $("detail-cover");
  const detailId = $("detail-id");
  const detailEpBadge = $("detail-ep-badge");
  const detailStatusWrap = $("detail-status-wrap");
  const detailStatus = $("detail-status");
  const detailViewsWrap = $("detail-views-wrap");
  const detailViews = $("detail-views");
  const detailTitle = $("detail-title");
  const detailDesc = $("detail-desc");
  const openBiliBtn = $("open-bili-btn");

  const langSelect = $("lang-select");
  const extractBtn = $("extract-btn");
  const extractBtnLabel = $("extract-btn-label");
  const selectAllCb = $("select-all-cb");
  const episodeList = $("episode-list");

  const progressFill = $("progress-fill");
  const statusDot = $("status-dot");
  const statusText = $("status-text");
  const openOutputBtn = $("open-output-btn");
  const cookieDot = $("cookie-dot");
  const userAvatar = $("user-avatar");
  const cookieLabel = $("cookie-label");
  const userVipTag = $("user-vip-tag");
  const appVersion = $("app-version");

  const settingsBtn = $("settings-btn");
  const settingsModal = $("settings-modal");
  const settingsClose = $("settings-close");
  const defaultPathInput = $("default-path-input");
  const browsePathBtn = $("browse-path-btn");
  const sessdataInput = $("sessdata-input");
  const settingsSave = $("settings-save");
  const settingsClear = $("settings-clear");

  // ------------------------------------------------------------------
  // UI Helpers
  // ------------------------------------------------------------------
  function setStatus(text, tone = "idle") {
    statusText.textContent = text;
    statusDot.className = "status-dot" + (tone !== "idle" ? ` ${tone}` : "");
  }

  function setProgress(percent) {
    progressFill.style.width = `${Math.max(0, Math.min(100, percent))}%`;
  }

  function showStage(mode, loadingMessage = "") {
    stageEmpty.classList.toggle("hidden", mode !== "empty");
    stageLoading.classList.toggle("hidden", mode !== "loading");
    stageDetail.classList.toggle("hidden", mode !== "detail");
    if (loadingMessage) stageLoadingText.textContent = loadingMessage;
  }

  function formatBytes(bytes) {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  function updateExtractButton() {
    if (!state.detail) {
      extractBtn.disabled = true;
      return;
    }
    const count = state.selectedEpIds.size;
    const hasLang = state.detail.languages && state.detail.languages.length > 0;
    extractBtn.disabled = state.extracting || count === 0 || !hasLang;
    if (state.extracting) {
      extractBtnLabel.textContent = "กำลังดึงซับ...";
    } else if (!hasLang) {
      extractBtnLabel.textContent = "ไม่มีไฟล์ซับ";
    } else {
      const fmt = state.format.toUpperCase();
      extractBtnLabel.textContent = `ดาวน์โหลด ${fmt} (${count})`;
    }
  }

  function updateCookieUi(active, user = null) {
    state.hasSessdata = active;
    cookieDot.classList.toggle("active", active && (!user || user.is_login));

    if (active && user && user.is_login && user.nickname) {
      cookieLabel.textContent = user.nickname;
      cookieLabel.className = "user-name logged-in";
      if (user.avatar) {
        userAvatar.src = user.avatar;
        userAvatar.classList.remove("hidden");
      } else {
        userAvatar.classList.add("hidden");
      }
      userVipTag.classList.toggle("hidden", !user.is_vip);
    } else if (active && user && !user.is_login) {
      cookieLabel.textContent = "Cookie หมดอายุ";
      cookieLabel.className = "user-name mono invalid";
      userAvatar.classList.add("hidden");
      userVipTag.classList.add("hidden");
    } else if (active) {
      cookieLabel.textContent = "Cookie Active";
      cookieLabel.className = "user-name mono muted";
      userAvatar.classList.add("hidden");
      userVipTag.classList.add("hidden");
    } else {
      cookieLabel.textContent = "Guest";
      cookieLabel.className = "user-name mono muted";
      userAvatar.classList.add("hidden");
      userVipTag.classList.add("hidden");
    }

    sessdataInput.placeholder = active
      ? "บันทึกไว้แล้ว (ใส่ค่าใหม่เพื่อเปลี่ยน)"
      : "เว้นว่างไว้เพื่อใช้งานแบบ Guest";
  }

  // ------------------------------------------------------------------
  // Render Left Rail
  // ------------------------------------------------------------------
  function renderResults() {
    resultCount.textContent = String(state.results.length);
    resultsList.innerHTML = "";

    if (state.results.length === 0) {
      resultsList.innerHTML = `
        <div class="rail-empty">
          <p class="rail-empty-desc">ไม่พบอนิเมะที่ตรงกับคำค้นหา</p>
        </div>
      `;
      return;
    }

    const frag = document.createDocumentFragment();
    state.results.forEach((item, idx) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "result-item" + (idx === state.activeIndex ? " active" : "");
      btn.dataset.index = String(idx);

      const epText = item.episode_count != null ? `${item.episode_count} ตอน` : "—";
      const appTag = item.mobile_only ? `<span class="tag-mono">APP</span>` : "";

      btn.innerHTML = `
        <div class="result-thumb">
          ${item.cover_url ? `<img src="${escapeAttr(item.cover_url)}" referrerpolicy="no-referrer" alt="" loading="lazy" />` : ""}
        </div>
        <div class="result-info">
          <div class="result-title">${escapeHtml(item.title)}</div>
          <div class="result-meta">
            <span class="mono">${epText}</span>
            ${appTag}
          </div>
        </div>
      `;

      btn.addEventListener("click", () => selectResult(idx));
      frag.appendChild(btn);
    });
    resultsList.appendChild(frag);
  }

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function escapeAttr(str) {
    return escapeHtml(str).replace(/'/g, "&#39;");
  }

  // ------------------------------------------------------------------
  // Render Right Detail Stage
  // ------------------------------------------------------------------
  function renderDetail(detail) {
    state.detail = detail;
    state.selectedEpIds = new Set(detail.episodes.map((e) => e.episode_id));

    detailId.textContent = `ID ${detail.season_id}`;
    detailEpBadge.textContent = `${detail.episodes.length} EPISODES`;

    if (detail.status_text) {
      detailStatus.textContent = detail.status_text.toUpperCase();
      detailStatusWrap.classList.remove("hidden");
    } else {
      detailStatusWrap.classList.add("hidden");
    }

    if (detail.views) {
      detailViews.textContent = detail.views;
      detailViewsWrap.classList.remove("hidden");
    } else {
      detailViewsWrap.classList.add("hidden");
    }

    detailTitle.textContent = detail.title;
    detailDesc.textContent = detail.description || "";
    detailDesc.classList.toggle("hidden", !detail.description);

    if (detail.cover_url) {
      detailCover.src = detail.cover_url;
      heroBackdrop.style.backgroundImage = `url("${detail.cover_url}")`;
    } else {
      detailCover.removeAttribute("src");
      heroBackdrop.style.backgroundImage = "none";
    }

    // Populate available languages (prefer th -> en -> first)
    langSelect.innerHTML = "";
    if (!detail.languages || detail.languages.length === 0) {
      const opt = document.createElement("option");
      opt.value = "";
      opt.textContent = "ไม่พบภาษาซับไตเติล";
      langSelect.appendChild(opt);
      langSelect.disabled = true;
    } else {
      langSelect.disabled = false;
      let defaultKey = detail.languages[0].key;
      if (detail.languages.some((l) => l.key === "th")) defaultKey = "th";
      else if (detail.languages.some((l) => l.key === "en")) defaultKey = "en";

      detail.languages.forEach((l) => {
        const opt = document.createElement("option");
        opt.value = l.key;
        opt.textContent = `${l.name} (${l.key})`;
        if (l.key === defaultKey) opt.selected = true;
        langSelect.appendChild(opt);
      });
    }

    // Populate episodes table
    selectAllCb.checked = true;
    episodeList.innerHTML = "";
    const width = Math.max(2, String(detail.episodes.length).length);
    const frag = document.createDocumentFragment();

    detail.episodes.forEach((ep) => {
      const row = document.createElement("div");
      row.className = "ep-row";
      row.dataset.epId = ep.episode_id;

      const epNum = String(ep.index).padStart(width, "0");
      const label = ep.long_title || ep.title_display || ep.short_title;
      const vipTag = ep.is_premium ? `<span class="tag-mono">VIP</span>` : "";

      row.innerHTML = `
        <label class="cb-wrap">
          <input type="checkbox" class="ep-cb" data-ep-id="${escapeAttr(ep.episode_id)}" checked />
          <span class="cb-box"></span>
        </label>
        <span class="ep-num">${epNum}</span>
        <div class="ep-title-cell">
          <span class="ep-title-text" title="${escapeAttr(label)}">${escapeHtml(label)}</span>
          ${vipTag}
        </div>
        <span class="ep-state" data-state-for="${escapeAttr(ep.episode_id)}">Ready</span>
      `;
      frag.appendChild(row);
    });

    episodeList.appendChild(frag);
    showStage("detail");
    updateExtractButton();
  }

  function resetEpisodeStates() {
    document.querySelectorAll(".ep-state").forEach((el) => {
      el.textContent = "Ready";
      el.className = "ep-state";
    });
  }

  function handleExtractProgress(data) {
    const el = document.querySelector(`[data-state-for="${CSS.escape(data.episode_id)}"]`);
    if (el) {
      if (data.state === "fetching") {
        el.textContent = "Fetching…";
        el.className = "ep-state fetching";
      } else if (data.state === "done") {
        el.textContent = `${Number(data.lines).toLocaleString()} lines ✓`;
        el.className = "ep-state done";
      } else if (data.state === "missing") {
        el.textContent = "No sub";
        el.className = "ep-state missing";
      } else if (data.state === "error") {
        el.textContent = "Error";
        el.className = "ep-state error";
      }
    }

    if (typeof data.completed === "number" && typeof data.total === "number" && data.total > 0) {
      const pct = (data.completed / data.total) * 100;
      setProgress(pct);
      const lines = Number(data.total_lines || 0).toLocaleString();
      setStatus(`กำลังดึงซับ ${data.completed} / ${data.total} ตอน · ${lines} บรรทัด`, "busy");
    }
  }

  // ------------------------------------------------------------------
  // Actions
  // ------------------------------------------------------------------
  async function performSearch(rawQuery) {
    const query = rawQuery.trim();
    if (!query || state.extracting) return;

    searchBtn.disabled = true;
    setStatus(`กำลังค้นหา "${query}"...`, "busy");
    setProgress(0);
    openOutputBtn.classList.add("hidden");

    try {
      const res = await invoke("search", { query });
      if (res.mode === "direct") {
        const d = res.detail;
        state.results = [
          {
            season_id: d.season_id,
            title: d.title,
            cover_url: d.cover_url,
            play_url: d.play_url,
            episode_count: d.episodes.length,
            status_text: d.status_text,
            views: d.views,
            description: d.description,
            mobile_only: false,
          },
        ];
        state.activeIndex = 0;
        renderResults();
        renderDetail(d);
        setStatus(`โหลดข้อมูล "${d.title}" (${d.episodes.length} ตอน) เรียบร้อย`, "ok");
      } else {
        state.results = res.items || [];
        state.activeIndex = -1;
        renderResults();
        if (state.results.length > 0) {
          setStatus(`พบ ${state.results.length} รายการสำหรับ "${query}"`, "ok");
          await selectResult(0);
        } else {
          state.detail = null;
          showStage("empty");
          setStatus(`ไม่พบผลลัพธ์สำหรับ "${query}"`, "err");
        }
      }
    } catch (err) {
      setStatus(err.message, "err");
    } finally {
      searchBtn.disabled = false;
    }
  }

  async function selectResult(idx) {
    if (idx < 0 || idx >= state.results.length || state.extracting) return;
    state.activeIndex = idx;

    document.querySelectorAll(".result-item").forEach((el, i) => {
      el.classList.toggle("active", i === idx);
    });

    const item = state.results[idx];
    showStage("loading", `กำลังโหลดรายการตอนและภาษาซับของ ${item.title}...`);
    setStatus(`กำลังโหลด ${item.title}...`, "busy");
    openOutputBtn.classList.add("hidden");

    try {
      const detail = await invoke("load_season", {
        season_id: item.season_id,
        cover_url: item.cover_url,
        description: item.description,
      });
      renderDetail(detail);
      setStatus(
        `${detail.title} · ${detail.episodes.length} ตอน · ${detail.languages.length} ภาษาซับ`,
        "ok"
      );
    } catch (err) {
      showStage("empty");
      setStatus(err.message, "err");
    }
  }

  async function performExtract() {
    if (!state.detail || state.extracting) return;
    const selected = state.detail.episodes.filter((ep) => state.selectedEpIds.has(ep.episode_id));
    if (selected.length === 0) return;

    const language = langSelect.value;
    if (!language) return;

    state.extracting = true;
    resetEpisodeStates();
    updateExtractButton();
    openOutputBtn.classList.add("hidden");
    setProgress(0);
    setStatus(
      state.defaultOutputDir
        ? `กำลังดึงซับไปยัง ${state.defaultOutputDir}...`
        : "เลือกตำแหน่งบันทึกไฟล์...",
      "busy"
    );

    try {
      const res = await invoke("extract", {
        season_id: state.detail.season_id,
        title: state.detail.title,
        language,
        format: state.format,
        output_mode: state.outputMode,
        total_episodes: state.detail.episodes.length,
        episodes: selected,
      });

      if (res.cancelled) {
        setStatus("ยกเลิกการบันทึกไฟล์", "idle");
        setProgress(0);
      } else {
        state.lastOutputPath = res.path;
        setProgress(100);
        const lines = Number(res.total_lines).toLocaleString();
        setStatus(
          `บันทึกเรียบร้อย · ${res.file_count} ไฟล์ · ${lines} บรรทัด (${state.format.toUpperCase()} · ${formatBytes(res.size_bytes)})`,
          "ok"
        );
        openOutputBtn.classList.remove("hidden");
      }
    } catch (err) {
      setProgress(0);
      setStatus(err.message, "err");
    } finally {
      state.extracting = false;
      updateExtractButton();
    }
  }

  // ------------------------------------------------------------------
  // Event Wiring
  // ------------------------------------------------------------------
  searchForm.addEventListener("submit", (e) => {
    e.preventDefault();
    performSearch(searchInput.value);
  });

  document.querySelectorAll("[data-fmt]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.format = btn.dataset.fmt;
      document.querySelectorAll("[data-fmt]").forEach((b) =>
        b.classList.toggle("active", b === btn)
      );
      updateExtractButton();
    });
  });

  document.querySelectorAll("[data-out]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.outputMode = btn.dataset.out;
      document.querySelectorAll("[data-out]").forEach((b) =>
        b.classList.toggle("active", b === btn)
      );
    });
  });

  selectAllCb.addEventListener("change", () => {
    if (!state.detail) return;
    const checked = selectAllCb.checked;
    state.selectedEpIds.clear();
    document.querySelectorAll(".ep-cb").forEach((cb) => {
      cb.checked = checked;
      if (checked) state.selectedEpIds.add(cb.dataset.epId);
    });
    updateExtractButton();
  });

  episodeList.addEventListener("change", (e) => {
    const cb = e.target.closest(".ep-cb");
    if (!cb || !state.detail) return;
    if (cb.checked) state.selectedEpIds.add(cb.dataset.epId);
    else state.selectedEpIds.delete(cb.dataset.epId);
    selectAllCb.checked = state.selectedEpIds.size === state.detail.episodes.length;
    updateExtractButton();
  });

  extractBtn.addEventListener("click", performExtract);

  openBiliBtn.addEventListener("click", () => {
    if (state.detail?.play_url) {
      invoke("open_url", { url: state.detail.play_url }).catch(() => {});
    }
  });

  openOutputBtn.addEventListener("click", () => {
    if (state.lastOutputPath) {
      invoke("open_path", { path: state.lastOutputPath }).catch(() => {});
    }
  });

  // Settings Modal
  function openSettings() {
    defaultPathInput.value = state.defaultOutputDir || "";
    sessdataInput.value = "";
    settingsModal.classList.remove("hidden");
    defaultPathInput.focus();
  }
  function closeSettings() {
    settingsModal.classList.add("hidden");
  }

  settingsBtn.addEventListener("click", openSettings);
  settingsClose.addEventListener("click", closeSettings);
  settingsModal.addEventListener("click", (e) => {
    if (e.target === settingsModal) closeSettings();
  });

  browsePathBtn.addEventListener("click", async () => {
    try {
      const res = await invoke("pick_default_dir");
      if (res.path) {
        defaultPathInput.value = res.path;
      }
    } catch (err) {
      setStatus(err.message, "err");
    }
  });

  settingsSave.addEventListener("click", async () => {
    try {
      const payload = {
        default_output_dir: defaultPathInput.value.trim(),
      };
      // Only update SESSDATA if user actually entered a new value
      if (sessdataInput.value.trim().length > 0) {
        payload.sessdata = sessdataInput.value.trim();
      }
      const res = await invoke("save_config", payload);
      state.defaultOutputDir = res.default_output_dir || "";
      updateCookieUi(Boolean(res.has_sessdata), res.user || null);
      sessdataInput.value = "";
      closeSettings();
      if (res.has_sessdata && res.user && res.user.is_login && res.user.nickname) {
        setStatus(`เข้าสู่ระบบในชื่อ ${res.user.nickname} และบันทึกการตั้งค่าเรียบร้อย`, "ok");
      } else if (res.has_sessdata && res.user && !res.user.is_login) {
        setStatus("บันทึกแล้ว แต่ค่า SESSDATA ไม่ถูกต้องหรือหมดอายุ", "err");
      } else {
        setStatus("บันทึกการตั้งค่าเรียบร้อย", "ok");
      }
    } catch (err) {
      setStatus(err.message, "err");
    }
  });

  settingsClear.addEventListener("click", async () => {
    try {
      const res = await invoke("save_config", {
        default_output_dir: "",
        sessdata: "",
      });
      state.defaultOutputDir = "";
      defaultPathInput.value = "";
      sessdataInput.value = "";
      updateCookieUi(Boolean(res.has_sessdata), null);
      closeSettings();
      setStatus("ล้างค่าการตั้งค่าทั้งหมดเรียบร้อย", "ok");
    } catch (err) {
      setStatus(err.message, "err");
    }
  });

  // Keyboard Navigation
  window.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      searchInput.focus();
      searchInput.select();
      return;
    }
    if (e.key === "Escape" && !settingsModal.classList.contains("hidden")) {
      closeSettings();
      return;
    }
    if (document.activeElement === searchInput || !settingsModal.classList.contains("hidden")) {
      return;
    }
    if (e.key === "ArrowDown" && state.results.length > 0) {
      e.preventDefault();
      const next = Math.min(state.results.length - 1, state.activeIndex + 1);
      if (next !== state.activeIndex) selectResult(next);
    } else if (e.key === "ArrowUp" && state.results.length > 0) {
      e.preventDefault();
      const prev = Math.max(0, state.activeIndex - 1);
      if (prev !== state.activeIndex) selectResult(prev);
    }
  });

  // Adapt shortcut hint for macOS (⌘ K)
  if (/Mac|iPhone|iPad/i.test(navigator.platform || navigator.userAgent)) {
    document.querySelectorAll("kbd").forEach((el) => {
      if (el.textContent.trim() === "Ctrl K") el.textContent = "⌘ K";
    });
  }

  // Initialize from Rust backend
  invoke("init")
    .then((info) => {
      state.defaultOutputDir = info.default_output_dir || "";
      updateCookieUi(Boolean(info.has_sessdata), info.user || null);
      if (info.version) appVersion.textContent = `v${info.version}`;
    })
    .catch(() => {});
})();

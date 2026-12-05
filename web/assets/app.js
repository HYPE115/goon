/* GOON manual — small, dependency-free behaviors. */
(function () {
  "use strict";

  var root = document.documentElement;

  /* ----------------------------------------------------------------------
     Theme
     ---------------------------------------------------------------------- */

  var THEME_KEY = "goon-manual-theme-v2";
  var themeButton = document.querySelector("[data-theme-toggle]");
  var themeLabel = document.querySelector("[data-theme-label]");

  function currentTheme() {
    return root.getAttribute("data-theme") === "paper" ? "paper" : "night";
  }

  function applyTheme(theme) {
    if (theme === "paper") {
      root.setAttribute("data-theme", "paper");
    } else {
      root.removeAttribute("data-theme");
    }
    if (themeLabel) {
      themeLabel.textContent = theme === "paper" ? "Paper" : "Night";
    }
    if (themeButton) {
      themeButton.setAttribute("aria-pressed", theme === "paper" ? "true" : "false");
    }
    try {
      localStorage.setItem(THEME_KEY, theme);
    } catch (error) {
      /* storage may be unavailable on file:// in some browsers */
    }
  }

  try {
    localStorage.removeItem("goon-manual-theme");
    var savedTheme = localStorage.getItem(THEME_KEY);
    if (savedTheme === "paper") {
      root.setAttribute("data-theme", "paper");
    }
  } catch (error) {
    /* ignore */
  }
  applyTheme(currentTheme());

  if (themeButton) {
    themeButton.addEventListener("click", function () {
      applyTheme(currentTheme() === "paper" ? "night" : "paper");
    });
  }

  /* ----------------------------------------------------------------------
     Code blocks: header, copy button, highlighting
     ---------------------------------------------------------------------- */

  var escapeHtml = function (text) {
    return text
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;");
  };

  var TOKEN_RE =
    /(\/\*[\s\S]*?\*\/|\/\/[^\n]*|#[^\n]*)|("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*')|(\b\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?\b)|(\b(?:let|const|function|fn|func|return|if|else|while|for|in|break|continue|true|false|nil|null|and|or|not|import|try|typeof|print)\b)/g;

  function highlight(source) {
    var out = "";
    var last = 0;
    var match;
    TOKEN_RE.lastIndex = 0;
    while ((match = TOKEN_RE.exec(source)) !== null) {
      out += escapeHtml(source.slice(last, match.index));
      var cls = match[1]
        ? "tok-com"
        : match[2]
        ? "tok-str"
        : match[3]
        ? "tok-num"
        : "tok-kw";
      out += '<span class="' + cls + '">' + escapeHtml(match[0]) + "</span>";
      last = match.index + match[0].length;
    }
    out += escapeHtml(source.slice(last));
    return out;
  }

  function copyText(text, button) {
    var done = function () {
      var previous = button.textContent;
      button.textContent = "copied";
      button.classList.add("copied");
      window.setTimeout(function () {
        button.textContent = previous;
        button.classList.remove("copied");
      }, 1400);
    };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(done, function () {
        fallbackCopy(text, done);
      });
    } else {
      fallbackCopy(text, done);
    }
  }

  function fallbackCopy(text, done) {
    var area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.left = "-9999px";
    document.body.appendChild(area);
    area.select();
    try {
      document.execCommand("copy");
      done();
    } catch (error) {
      /* nothing else to try */
    }
    document.body.removeChild(area);
  }

  Array.prototype.forEach.call(document.querySelectorAll(".code"), function (block) {
    var code = block.querySelector("code");
    if (!code) {
      return;
    }
    var language = (code.getAttribute("data-lang") || block.getAttribute("data-lang") || "goon").toLowerCase();
    if (language === "goon") {
      code.innerHTML = highlight(code.textContent);
    }

    var head = document.createElement("div");
    head.className = "code-head";

    var label = document.createElement("span");
    label.className = "code-label";
    label.textContent = block.getAttribute("data-label") || language || "source";

    var copy = document.createElement("button");
    copy.type = "button";
    copy.className = "code-copy";
    copy.textContent = "copy";
    copy.addEventListener("click", function () {
      copyText(code.textContent, copy);
    });

    head.appendChild(label);
    head.appendChild(copy);
    block.insertBefore(head, block.firstChild);
  });

  /* ----------------------------------------------------------------------
     Table of contents
     ---------------------------------------------------------------------- */

  var prose = document.querySelector(".prose");
  var tocNav = document.querySelector("[data-toc]");

  function slugify(text) {
    return text
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "");
  }

  var headings = [];
  if (prose) {
    headings = Array.prototype.slice.call(prose.querySelectorAll("h2, h3"));
    headings.forEach(function (heading) {
      if (!heading.id) {
        heading.id = slugify(heading.textContent);
      }
    });
  }

  if (tocNav && headings.length) {
    headings.forEach(function (heading) {
      var link = document.createElement("a");
      link.href = "#" + heading.id;
      link.textContent = heading.textContent.replace(/^§\s*\d+\s*/, "");
      if (heading.tagName === "H3") {
        link.className = "toc-sub";
      }
      link.addEventListener("click", function () {
        setActiveToc(link);
      });
      tocNav.appendChild(link);
    });

    var tocLinks = Array.prototype.slice.call(tocNav.querySelectorAll("a"));

    function setActiveToc(link) {
      tocLinks.forEach(function (item) {
        item.classList.toggle("active", item === link);
      });
    }

    if ("IntersectionObserver" in window) {
      var headingObserver = new IntersectionObserver(
        function (entries) {
          entries.forEach(function (entry) {
            if (!entry.isIntersecting) {
              return;
            }
            var id = entry.target.id;
            tocLinks.forEach(function (link) {
              link.classList.toggle("active", link.getAttribute("href") === "#" + id);
            });
          });
        },
        { rootMargin: "-15% 0px -70% 0px", threshold: 0 }
      );
      headings.forEach(function (heading) {
        headingObserver.observe(heading);
      });
    }
  }

  /* ----------------------------------------------------------------------
     Search
     ---------------------------------------------------------------------- */

  var INDEX = [
    { page: "Learn", href: "learn.html#hello", title: "Hello, world", keywords: "first program print string beginner" },
    { page: "Learn", href: "learn.html#values", title: "Values and variables", keywords: "let const number string arithmetic" },
    { page: "Learn", href: "learn.html#decisions", title: "Making decisions", keywords: "if else condition truthiness" },
    { page: "Learn", href: "learn.html#loops", title: "Loops", keywords: "for while break continue" },
    { page: "Learn", href: "learn.html#functions", title: "Functions", keywords: "closure return arguments" },
    { page: "Learn", href: "learn.html#collections", title: "Lists and maps", keywords: "push keys index negative" },
    { page: "Learn", href: "learn.html#program", title: "A complete program", keywords: "classify scores example" },
    { page: "Learn", href: "learn.html#errors", title: "Errors and try", keywords: "error try ok message" },
    { page: "Learn", href: "learn.html#next", title: "Where to go next", keywords: "links examples" },
    { page: "Language", href: "language.html#values", title: "Values and types", keywords: "nil boolean number string list map function" },
    { page: "Language", href: "language.html#variables", title: "Variables, constants and scope", keywords: "let const scope closure" },
    { page: "Language", href: "language.html#operators", title: "Operators", keywords: "arithmetic comparison logical and or not" },
    { page: "Language", href: "language.html#truthiness", title: "Truthiness", keywords: "false nil falsy" },
    { page: "Language", href: "language.html#control-flow", title: "Control flow", keywords: "if else while for break continue" },
    { page: "Language", href: "language.html#functions", title: "Functions and closures", keywords: "fn func return anonymous hoisting" },
    { page: "Language", href: "language.html#lists", title: "Lists", keywords: "index negative push pop sort" },
    { page: "Language", href: "language.html#maps", title: "Maps", keywords: "keys values delete dot access" },
    { page: "Language", href: "language.html#errors", title: "Errors and try", keywords: "error assert try stack hint" },
    { page: "Builtins", href: "builtins.html#groups", title: "Builtin groups", keywords: "reference output collections conversion strings math" },
    { page: "Builtins", href: "builtins.html#math", title: "Numbers and constants", keywords: "pi tau infinity nan range round" },
    { page: "Builtins", href: "builtins.html#collections", title: "Collections and strings", keywords: "sort join split replace trim" },
    { page: "Builtins", href: "builtins.html#system", title: "Files, processes and environment", keywords: "readFile writeFile exec env cwd" },
    { page: "Builtins", href: "builtins.html#graphics", title: "Graphics canvas", keywords: "gfx canvas pixel bmp ppm" },
    { page: "Builtins", href: "builtins.html#modules", title: "Modules and the standard library", keywords: "import require lib collections strings math maps sets paths base64 csv random datetime cli colors testing" },
    { page: "Builtins", href: "builtins.html#diagnostics", title: "Diagnostics", keywords: "error assert try" },
    { page: "Interface", href: "interface.html#window", title: "Themed windows and title bars", keywords: "uiWindowStyled uiWindowEx frameless titlebar dark colors" },
    { page: "Interface", href: "interface.html#widgets", title: "Widgets and styles", keywords: "uiButton uiCheckbox uiProgress uiPanel uiStyle variant" },
    { page: "Interface", href: "interface.html#events", title: "Events", keywords: "click paint timer resize wheel key mouse" },
    { page: "Interface", href: "interface.html#canvas", title: "Canvas and drawing", keywords: "uiCanvas uiDrawLine uiFillRect gradient text image" },
    { page: "Interface", href: "interface.html#dialogs", title: "Dialogs, clipboard and cursors", keywords: "uiChooseFile uiSaveFile uiOpenUrl clipboard cursor" },
    { page: "Interface", href: "interface.html#example", title: "A complete app: GOON Lab", keywords: "example dashboard reactive canvas screenshot" },
    { page: "Interface", href: "interface.html#platform", title: "Platform notes", keywords: "windows dpi bmp ffi" },
    { page: "Toolchain", href: "toolchain.html#cli", title: "Command line", keywords: "repl run check tokens ast wrap update options" },
    { page: "Toolchain", href: "toolchain.html#packaging", title: "Packaging programs", keywords: "wrap exe iso zip gui" },
    { page: "Toolchain", href: "toolchain.html#installing", title: "Installing", keywords: "setup machine path start menu desktop uninstall" },
    { page: "Toolchain", href: "toolchain.html#permissions", title: "Permissions and rings", keywords: "ring kernel system user sandbox admin grant revoke" },
    { page: "Toolchain", href: "toolchain.html#selfhost", title: "Self-hosting and bootstrap", keywords: "selfhost interpreter stages" },
    { page: "Toolchain", href: "toolchain.html#layout", title: "Project layout", keywords: "src lib examples tests" },
    { page: "Toolchain", href: "toolchain.html#roadmap", title: "Roadmap and design notes", keywords: "compiler vm bytecode pattern matching" },
    { page: "Home", href: "index.html#shape", title: "The shape of the language", keywords: "values functions collections errors" },
    { page: "Home", href: "index.html#engines", title: "Two engines, one language", keywords: "rust selfhost bootstrap" },
    { page: "Home", href: "index.html#library", title: "Standard library", keywords: "modules collections strings math" },
    { page: "Home", href: "index.html#interface", title: "The interface toolkit", keywords: "gui windows canvas widgets" },
    { page: "Home", href: "index.html#start", title: "Quick start", keywords: "cargo build install run" }
  ];

  if (!document.querySelector("[data-search-dialog]")) {
    var searchShell = document.createElement("dialog");
    searchShell.className = "search-dialog";
    searchShell.setAttribute("data-search-dialog", "");
    searchShell.setAttribute("aria-label", "Search the manual");
    searchShell.innerHTML =
      '<div class="search-head">' +
      '<input class="search-input" data-search-input type="search" placeholder="Search the manual…" autocomplete="off" spellcheck="false" aria-label="Search the manual">' +
      '<button class="search-close" type="button" data-search-close>esc</button>' +
      "</div>" +
      '<ul class="search-results" data-search-results></ul>' +
      '<p class="search-hint"><span>↑ ↓ to move · enter to open</span><span>esc to close</span></p>';
    document.body.appendChild(searchShell);
  }

  var dialog = document.querySelector("[data-search-dialog]");
  var input = document.querySelector("[data-search-input]");
  var results = document.querySelector("[data-search-results]");
  var selected = -1;

  function renderResults(query) {
    if (!results) {
      return;
    }
    var terms = query.toLowerCase().split(/\s+/).filter(Boolean);
    var matches = INDEX.filter(function (entry) {
      if (!terms.length) {
        return true;
      }
      var haystack = (entry.title + " " + entry.page + " " + entry.keywords).toLowerCase();
      return terms.every(function (term) {
        return haystack.indexOf(term) !== -1;
      });
    }).slice(0, 14);

    results.innerHTML = "";
    selected = matches.length ? 0 : -1;

    if (!matches.length) {
      var empty = document.createElement("li");
      empty.className = "search-empty";
      empty.textContent = "No entry matches “" + query + "”.";
      results.appendChild(empty);
      return;
    }

    matches.forEach(function (entry, index) {
      var item = document.createElement("li");
      item.className = "search-result";
      var link = document.createElement("a");
      link.href = entry.href;
      link.className = index === selected ? "selected" : "";
      var page = document.createElement("span");
      page.className = "page";
      page.textContent = entry.page;
      var title = document.createElement("span");
      title.textContent = entry.title;
      link.appendChild(page);
      link.appendChild(title);
      item.appendChild(link);
      results.appendChild(item);
    });
  }

  function moveSelection(delta) {
    var links = results ? results.querySelectorAll("a") : [];
    if (!links.length) {
      return;
    }
    selected = (selected + delta + links.length) % links.length;
    Array.prototype.forEach.call(links, function (link, index) {
      link.classList.toggle("selected", index === selected);
      if (index === selected) {
        link.scrollIntoView({ block: "nearest" });
      }
    });
  }

  function openSearch() {
    if (!dialog) {
      return;
    }
    if (typeof dialog.showModal === "function") {
      dialog.showModal();
    } else {
      dialog.setAttribute("open", "");
    }
    if (input) {
      input.value = "";
      renderResults("");
      input.focus();
    }
  }

  function closeSearch() {
    if (!dialog) {
      return;
    }
    if (typeof dialog.close === "function") {
      dialog.close();
    } else {
      dialog.removeAttribute("open");
    }
  }

  Array.prototype.forEach.call(document.querySelectorAll("[data-search-open]"), function (button) {
    button.addEventListener("click", openSearch);
  });

  Array.prototype.forEach.call(document.querySelectorAll("[data-search-close]"), function (button) {
    button.addEventListener("click", closeSearch);
  });

  if (input) {
    input.addEventListener("input", function () {
      renderResults(input.value);
    });
    input.addEventListener("keydown", function (event) {
      if (event.key === "ArrowDown") {
        event.preventDefault();
        moveSelection(1);
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        moveSelection(-1);
      } else if (event.key === "Enter") {
        var links = results ? results.querySelectorAll("a") : [];
        if (links[selected]) {
          event.preventDefault();
          window.location.href = links[selected].getAttribute("href");
        }
      }
    });
  }

  if (dialog) {
    dialog.addEventListener("click", function (event) {
      if (event.target === dialog) {
        closeSearch();
      }
    });
  }

  document.addEventListener("keydown", function (event) {
    var target = event.target;
    var typing =
      target &&
      (target.tagName === "INPUT" ||
        target.tagName === "TEXTAREA" ||
        target.tagName === "SELECT" ||
        target.isContentEditable);
    if (typing) {
      return;
    }
    if (event.key === "/" || ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k")) {
      event.preventDefault();
      openSearch();
    }
  });

  /* ----------------------------------------------------------------------
     Reveal on scroll
     ---------------------------------------------------------------------- */

  var revealItems = Array.prototype.slice.call(document.querySelectorAll("[data-reveal]"));
  if (revealItems.length && "IntersectionObserver" in window) {
    revealItems.forEach(function (item, index) {
      item.classList.add("will-reveal");
      item.style.transitionDelay = (index % 4) * 55 + "ms";
    });
    var revealObserver = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          if (entry.isIntersecting) {
            entry.target.classList.add("in");
            revealObserver.unobserve(entry.target);
          }
        });
      },
      { rootMargin: "0px 0px -8% 0px", threshold: 0.08 }
    );
    revealItems.forEach(function (item) {
      revealObserver.observe(item);
    });
  }

  /* ----------------------------------------------------------------------
     Interactive interface demo
     ---------------------------------------------------------------------- */

  var demo = document.querySelector("[data-ui-demo]");
  if (demo) {
    var demoTabs = Array.prototype.slice.call(demo.querySelectorAll("[data-demo-tab]"));
    var demoPanels = Array.prototype.slice.call(demo.querySelectorAll("[data-demo-panel]"));
    var demoTitle = demo.querySelector("[data-wm-title]");
    var demoLog = demo.querySelector("[data-demo-log]");

    function logEvent(type, control, detail) {
      if (!demoLog) {
        return;
      }
      var item = document.createElement("li");
      var typeCell = document.createElement("span");
      typeCell.className = "log-type";
      typeCell.textContent = type;
      var controlCell = document.createElement("span");
      controlCell.className = "log-control";
      controlCell.textContent = control;
      var detailCell = document.createElement("span");
      detailCell.className = "log-detail";
      detailCell.textContent = detail || "";
      item.appendChild(typeCell);
      item.appendChild(controlCell);
      item.appendChild(detailCell);
      demoLog.appendChild(item);
      while (demoLog.children.length > 12) {
        demoLog.removeChild(demoLog.firstElementChild);
      }
      demoLog.scrollTop = demoLog.scrollHeight;
    }

    function selectTab(name, focus) {
      demoTabs.forEach(function (tab) {
        var active = tab.getAttribute("data-demo-tab") === name;
        tab.setAttribute("aria-selected", active ? "true" : "false");
        tab.tabIndex = active ? 0 : -1;
        if (active && focus) {
          tab.focus();
        }
      });
      demoPanels.forEach(function (panel) {
        var active = panel.getAttribute("data-demo-panel") === name;
        panel.classList.toggle("is-active", active);
        if (active) {
          panel.removeAttribute("hidden");
        } else {
          panel.setAttribute("hidden", "");
        }
      });
      if (demoTitle) {
        demoTitle.textContent = "GOON · " + name.charAt(0).toUpperCase() + name.slice(1);
      }
      if (name === "canvas") {
        startCanvas();
      } else {
        stopCanvas();
      }
      logEvent("tab", name, "view switched");
    }

    demoTabs.forEach(function (tab, index) {
      tab.addEventListener("click", function () {
        selectTab(tab.getAttribute("data-demo-tab"));
      });
      tab.addEventListener("keydown", function (event) {
        var next = null;
        if (event.key === "ArrowDown" || event.key === "ArrowRight") {
          next = (index + 1) % demoTabs.length;
        } else if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
          next = (index - 1 + demoTabs.length) % demoTabs.length;
        } else if (event.key === "Home") {
          next = 0;
        } else if (event.key === "End") {
          next = demoTabs.length - 1;
        }
        if (next !== null) {
          event.preventDefault();
          selectTab(demoTabs[next].getAttribute("data-demo-tab"), true);
        }
      });
    });

    /* Window panel: accent color and chrome toggles. */
    var demoSwatches = Array.prototype.slice.call(demo.querySelectorAll("[data-wm-accent]"));
    var demoReadout = demo.querySelector("[data-wm-readout]");
    var demoChrome = { rounded: true, shadow: true };

    function updateReadout() {
      if (!demoReadout) {
        return;
      }
      var chosen = demoSwatches.filter(function (swatch) {
        return swatch.getAttribute("aria-pressed") === "true";
      })[0];
      var color = chosen ? chosen.getAttribute("data-wm-accent") : "#5B8CFF";
      demoReadout.textContent =
        "accent " + color +
        " · radius " + (demoChrome.rounded ? "9px" : "0px") +
        " · shadow " + (demoChrome.shadow ? "on" : "off");
    }

    demoSwatches.forEach(function (swatch) {
      swatch.addEventListener("click", function () {
        demoSwatches.forEach(function (other) {
          other.setAttribute("aria-pressed", other === swatch ? "true" : "false");
        });
        demo.style.setProperty("--wm-accent", swatch.getAttribute("data-wm-accent"));
        demo.style.setProperty("--wm-accent-text", swatch.getAttribute("data-wm-accent-text"));
        updateReadout();
        logEvent("style", "accent", swatch.getAttribute("data-wm-accent"));
      });
    });

    Array.prototype.forEach.call(demo.querySelectorAll("[data-wm-toggle]"), function (toggle) {
      toggle.addEventListener("change", function () {
        var key = toggle.getAttribute("data-wm-toggle");
        demoChrome[key] = toggle.checked;
        demo.classList.toggle("no-radius", !demoChrome.rounded);
        demo.classList.toggle("no-shadow", !demoChrome.shadow);
        updateReadout();
        logEvent("chrome", key, toggle.checked ? "on" : "off");
      });
    });
    updateReadout();

    /* Widgets panel. */
    var demoSlider = demo.querySelector("[data-demo-slider]");
    var demoProgress = demo.querySelector("[data-demo-progress]");
    var demoProgressBar = demo.querySelector("[data-demo-progress-bar]");
    var demoGreeting = demo.querySelector("[data-demo-greeting]");
    var demoName = demo.querySelector("[data-demo-input]");

    if (demoSlider) {
      demoSlider.addEventListener("input", function () {
        if (demoProgress) {
          demoProgress.textContent = demoSlider.value + "%";
        }
        if (demoProgressBar) {
          demoProgressBar.style.width = demoSlider.value + "%";
        }
      });
      demoSlider.addEventListener("change", function () {
        logEvent("progress", "uiProgress", demoSlider.value + "%");
      });
    }

    Array.prototype.forEach.call(demo.querySelectorAll("[data-demo-action]"), function (button) {
      button.addEventListener("click", function () {
        var action = button.getAttribute("data-demo-action");
        if (action === "Run" && demoGreeting) {
          var who = demoName && demoName.value.trim() ? demoName.value.trim() : "world";
          demoGreeting.textContent = "Hello, " + who + "!";
        }
        logEvent("click", action, "x=" + (button.offsetLeft + 8) + " y=" + (button.offsetTop + 4));
      });
    });

    var demoCheckbox = demo.querySelector("[data-demo-checkbox]");
    if (demoCheckbox) {
      demoCheckbox.addEventListener("change", function () {
        logEvent("click", "uiCheckbox", demoCheckbox.checked ? "checked" : "unchecked");
      });
    }

    var demoClear = demo.querySelector("[data-demo-clear]");
    if (demoClear && demoLog) {
      demoClear.addEventListener("click", function () {
        demoLog.innerHTML = "";
        logEvent("ready", "uiRun", "waiting for input");
      });
    }

    /* Canvas panel: a small paint loop. */
    var demoCanvas = demo.querySelector("[data-demo-canvas]");
    var demoFrames = demo.querySelector("[data-demo-frames]");
    var demoPause = demo.querySelector("[data-demo-pause]");
    var canvasRun = { running: false, paused: false, frame: 0, raf: 0, phase: 0 };
    var canvasSurface = { ctx: null, width: 0, height: 0, dpr: 0 };

    function ensureCanvas() {
      if (!demoCanvas) {
        return null;
      }
      var dpr = window.devicePixelRatio || 1;
      var width = demoCanvas.clientWidth || (demoCanvas.parentElement ? demoCanvas.parentElement.clientWidth : 0) || 320;
      var height = demoCanvas.clientHeight || 170;
      if (
        canvasSurface.ctx &&
        canvasSurface.width === width &&
        canvasSurface.height === height &&
        canvasSurface.dpr === dpr
      ) {
        return canvasSurface;
      }
      demoCanvas.width = Math.round(width * dpr);
      demoCanvas.height = Math.round(height * dpr);
      var ctx = demoCanvas.getContext("2d");
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      canvasSurface = { ctx: ctx, width: width, height: height, dpr: dpr };
      return canvasSurface;
    }

    function drawFrame() {
      if (!canvasRun.running || canvasRun.paused) {
        return;
      }
      var surface = ensureCanvas();
      if (!surface) {
        return;
      }
      var ctx = surface.ctx;
      var width = surface.width;
      var height = surface.height;
      ctx.clearRect(0, 0, width, height);
      ctx.fillStyle = "#0b0d10";
      ctx.fillRect(0, 0, width, height);

      ctx.strokeStyle = "rgba(255,255,255,0.06)";
      ctx.lineWidth = 1;
      for (var gx = 0; gx <= width; gx += Math.max(32, width / 8)) {
        ctx.beginPath();
        ctx.moveTo(gx, 0);
        ctx.lineTo(gx, height);
        ctx.stroke();
      }
      for (var gy = 0; gy <= height; gy += Math.max(24, height / 5)) {
        ctx.beginPath();
        ctx.moveTo(0, gy);
        ctx.lineTo(width, gy);
        ctx.stroke();
      }

      var accent = getComputedStyle(demo).getPropertyValue("--wm-accent").trim() || "#5b8cff";
      var waves = [
        { color: accent, amp: height * 0.28, freq: 0.055, phase: canvasRun.phase },
        { color: "#41d1a7", amp: height * 0.18, freq: 0.035, phase: canvasRun.phase * 0.7 }
      ];
      waves.forEach(function (wave) {
        ctx.beginPath();
        for (var x = 0; x <= width; x += 2) {
          var y = height / 2 + Math.sin(x * wave.freq + wave.phase) * wave.amp;
          if (x === 0) {
            ctx.moveTo(x, y);
          } else {
            ctx.lineTo(x, y);
          }
        }
        ctx.strokeStyle = wave.color;
        ctx.lineWidth = 1.6;
        ctx.stroke();
      });

      canvasRun.phase += 0.035;
      canvasRun.frame += 1;
      if (demoFrames && canvasRun.frame % 10 === 0) {
        demoFrames.textContent = "frame " + canvasRun.frame;
      }
      canvasRun.raf = requestAnimationFrame(drawFrame);
    }

    function startCanvas() {
      if (!demoCanvas || canvasRun.running) {
        return;
      }
      canvasRun.running = true;
      canvasRun.paused = false;
      if (demoPause) {
        demoPause.textContent = "Pause";
      }
      canvasRun.raf = requestAnimationFrame(drawFrame);
    }

    function stopCanvas() {
      canvasRun.running = false;
      if (canvasRun.raf) {
        cancelAnimationFrame(canvasRun.raf);
      }
      canvasRun.raf = 0;
    }

    if (demoPause) {
      demoPause.addEventListener("click", function () {
        canvasRun.paused = !canvasRun.paused;
        demoPause.textContent = canvasRun.paused ? "Resume" : "Pause";
        logEvent("click", "uiCanvas", canvasRun.paused ? "paused" : "resumed");
        if (canvasRun.paused) {
          if (canvasRun.raf) {
            cancelAnimationFrame(canvasRun.raf);
          }
          canvasRun.raf = 0;
        } else if (canvasRun.running) {
          canvasRun.raf = requestAnimationFrame(drawFrame);
        }
      });
    }
  }

  /* ----------------------------------------------------------------------
     GOON Lab reconstruction
     ---------------------------------------------------------------------- */

  var lab = document.querySelector("[data-lab]");
  if (lab) {
    var labState = {
      count: 0,
      goal: 12,
      view: "chart",
      log: [{ type: "ready", control: "uiRun", detail: "click +1" }],
      history: []
    };

    var labCanvas = lab.querySelector("[data-lab-canvas]");
    var labMeta = lab.querySelector("[data-lab-meta]");
    var labProgress = lab.querySelector("[data-lab-progress]");
    var labPercent = lab.querySelector("[data-lab-percent]");
    var labStatus = lab.querySelector("[data-lab-status]");
    var labLogList = lab.querySelector("[data-lab-log]");
    var labViews = Array.prototype.slice.call(lab.querySelectorAll("[data-lab-view]"));
    var labChartPanel = lab.querySelector("#lab-panel-chart");
    var labLogPanel = lab.querySelector("#lab-panel-log");

    var labShown = 0;
    var labTarget = 0;
    var labRaf = 0;
    var labSurface = { ctx: null, width: 0, height: 0, dpr: 0 };

    function labLogLine(type, control, detail) {
      labState.log.push({ type: type, control: control, detail: detail });
      while (labState.log.length > 8) {
        labState.log.shift();
      }
      labRenderLog();
    }

    function labRenderLog() {
      if (!labLogList) {
        return;
      }
      labLogList.innerHTML = "";
      labState.log.forEach(function (entry) {
        var item = document.createElement("li");
        var type = document.createElement("span");
        type.className = "log-type";
        type.textContent = entry.type;
        var control = document.createElement("span");
        control.className = "log-control";
        control.textContent = entry.control;
        var detail = document.createElement("span");
        detail.className = "log-detail";
        detail.textContent = entry.detail;
        item.appendChild(type);
        item.appendChild(control);
        item.appendChild(detail);
        labLogList.appendChild(item);
      });
      labLogList.scrollTop = labLogList.scrollHeight;
    }

    function labEnsureCanvas() {
      if (!labCanvas) {
        return null;
      }
      var dpr = window.devicePixelRatio || 1;
      var width = labCanvas.clientWidth || 360;
      var height = labCanvas.clientHeight || 200;
      if (
        labSurface.ctx &&
        labSurface.width === width &&
        labSurface.height === height &&
        labSurface.dpr === dpr
      ) {
        return labSurface;
      }
      labCanvas.width = Math.round(width * dpr);
      labCanvas.height = Math.round(height * dpr);
      var ctx = labCanvas.getContext("2d");
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      labSurface = { ctx: ctx, width: width, height: height, dpr: dpr };
      return labSurface;
    }

    function labDraw() {
      var surface = labEnsureCanvas();
      if (!surface) {
        return;
      }
      var ctx = surface.ctx;
      var width = surface.width;
      var height = surface.height;

      ctx.clearRect(0, 0, width, height);
      var background = ctx.createLinearGradient(0, 0, 0, height);
      background.addColorStop(0, "#12140f");
      background.addColorStop(1, "#070805");
      ctx.fillStyle = background;
      ctx.fillRect(0, 0, width, height);

      ctx.strokeStyle = "rgba(255,255,255,0.055)";
      ctx.lineWidth = 1;
      for (var gx = 0; gx <= width; gx += Math.max(30, width / 10)) {
        ctx.beginPath();
        ctx.moveTo(gx, 0);
        ctx.lineTo(gx, height);
        ctx.stroke();
      }
      for (var gy = 0; gy <= height; gy += Math.max(24, height / 5)) {
        ctx.beginPath();
        ctx.moveTo(0, gy);
        ctx.lineTo(width, gy);
        ctx.stroke();
      }

      var accent = getComputedStyle(lab).getPropertyValue("--wm-accent").trim() || "#c8f04a";
      var cx = Math.min(width * 0.34, 168);
      var cy = height / 2;
      var radius = Math.min(width, height) * 0.3;
      var segments = 72;
      for (var i = 0; i < segments; i += 1) {
        var from = (i * 2 * Math.PI) / segments - Math.PI / 2;
        var to = ((i + 1) * 2 * Math.PI) / segments - Math.PI / 2;
        ctx.beginPath();
        ctx.moveTo(cx + Math.cos(from) * radius, cy + Math.sin(from) * radius);
        ctx.lineTo(cx + Math.cos(to) * radius, cy + Math.sin(to) * radius);
        ctx.strokeStyle = i < labShown * segments ? accent : "#22261c";
        ctx.lineWidth = 6;
        ctx.stroke();
      }

      var dotAngle = labShown * 2 * Math.PI - Math.PI / 2;
      ctx.beginPath();
      ctx.arc(cx + Math.cos(dotAngle) * radius, cy + Math.sin(dotAngle) * radius, 5, 0, Math.PI * 2);
      ctx.fillStyle = "#41d1a7";
      ctx.fill();

      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillStyle = "#efe9d8";
      ctx.font = "600 32px Candara, 'Segoe UI', sans-serif";
      ctx.fillText(String(labState.count), cx, cy - 8);
      ctx.fillStyle = "#8a8373";
      ctx.font = "10px 'Cascadia Mono', Consolas, monospace";
      ctx.fillText("of " + labState.goal, cx, cy + 18);

      var baseX = Math.max(cx + radius + 38, width * 0.6);
      var baseY = height - 34;
      var barWidth = 12;
      var gap = 7;
      var bars = labState.history.slice(-10);
      bars.forEach(function (value, index) {
        var barHeight = Math.min(value * 12, height - 80);
        var x = baseX + index * (barWidth + gap);
        if (x + barWidth < width - 8) {
          ctx.fillStyle = "#5b8cff";
          ctx.fillRect(x, baseY - barHeight, barWidth, barHeight);
        }
      });
      ctx.textAlign = "left";
      ctx.fillStyle = "#6f7684";
      ctx.font = "9px 'Cascadia Mono', Consolas, monospace";
      ctx.fillText("history", baseX, height - 16);
    }

    function labAnimate(target) {
      labTarget = Math.max(0, Math.min(1, target));
      if (labRaf) {
        return;
      }
      function step() {
        var difference = labTarget - labShown;
        if (Math.abs(difference) < 0.002) {
          labShown = labTarget;
          labDraw();
          labRaf = 0;
          return;
        }
        labShown += difference * 0.22;
        labDraw();
        labRaf = requestAnimationFrame(step);
      }
      labRaf = requestAnimationFrame(step);
    }

    function labRender(animate) {
      var fraction = labState.goal > 0 ? labState.count / labState.goal : 0;
      var percent = Math.max(0, Math.min(100, Math.round(fraction * 100)));
      if (labMeta) {
        labMeta.textContent = labState.count + " / " + labState.goal;
      }
      if (labProgress) {
        labProgress.style.width = percent + "%";
      }
      if (labPercent) {
        labPercent.textContent = percent + "%";
      }
      if (labStatus) {
        labStatus.textContent =
          labState.count >= labState.goal
            ? "goal reached"
            : labState.goal - labState.count + " to go";
      }
      labRenderLog();
      if (labState.view === "chart") {
        if (animate) {
          labAnimate(fraction);
        } else {
          labShown = fraction;
          labDraw();
        }
      }
    }

    function labRemember() {
      labState.history.push(labState.count);
      while (labState.history.length > 12) {
        labState.history.shift();
      }
    }

    function labBump(delta) {
      var next = labState.count + delta;
      if (next < 0) {
        next = 0;
      }
      labState.count = next;
      labRemember();
      labLogLine("count", "state", String(next));
      labRender(true);
    }

    Array.prototype.forEach.call(lab.querySelectorAll("[data-lab-inc]"), function (button) {
      button.addEventListener("click", function () {
        labBump(1);
      });
    });
    Array.prototype.forEach.call(lab.querySelectorAll("[data-lab-dec]"), function (button) {
      button.addEventListener("click", function () {
        labBump(-1);
      });
    });
    Array.prototype.forEach.call(lab.querySelectorAll("[data-lab-goal]"), function (button) {
      button.addEventListener("click", function () {
        labState.goal += 4;
        labLogLine("goal", "state", String(labState.goal));
        labRender(true);
      });
    });
    Array.prototype.forEach.call(lab.querySelectorAll("[data-lab-reset]"), function (button) {
      button.addEventListener("click", function () {
        labState.count = 0;
        labState.history = [];
        labLogLine("reset", "state", "0");
        labRender(true);
      });
    });

    labViews.forEach(function (button, index) {
      button.addEventListener("click", function () {
        var view = button.getAttribute("data-lab-view");
        labState.view = view;
        labViews.forEach(function (other) {
          var active = other === button;
          other.setAttribute("aria-selected", active ? "true" : "false");
          other.tabIndex = active ? 0 : -1;
        });
        if (labChartPanel) {
          labChartPanel.hidden = view !== "chart";
        }
        if (labLogPanel) {
          labLogPanel.hidden = view !== "log";
        }
        labLogLine("view", view, "switched");
        if (view === "chart") {
          labShown = labTarget;
          labDraw();
        }
      });
      button.addEventListener("keydown", function (event) {
        var next = null;
        if (event.key === "ArrowDown" || event.key === "ArrowRight") {
          next = (index + 1) % labViews.length;
        } else if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
          next = (index - 1 + labViews.length) % labViews.length;
        }
        if (next !== null) {
          event.preventDefault();
          labViews[next].focus();
          labViews[next].click();
        }
      });
    });

    window.addEventListener("resize", function () {
      if (labState.view === "chart") {
        labSurface = { ctx: null, width: 0, height: 0, dpr: 0 };
        labDraw();
      }
    });

    labRender(false);
  }
})();

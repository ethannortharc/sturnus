#!/bin/sh
# Sturnus: looks at the computer it is run on, for what a web page is not allowed to see there: whether something on it
# reads what a browser shows, or keeps it. It only reads. It changes nothing, writes no file, and sends nothing: what it
# found is on this screen and nowhere else. The one address it asks is Sturnus's own.
#
#   curl -fsS 'https://MACHINE.TAILNET.ts.net:7443/there.sh' | sh        (…/there.sh?en in English)
#
# Sturnus writes three things into it as it hands it out: its address, its certificate's fingerprint, the language.
# (docs/design/briefs/83-access-check.md)

AT='@@AT@@'
PRINT='@@PRINT@@'
SAYS='@@LANG@@'

t() { if [ "$SAYS" = en ]; then printf '%s' "$2"; else printf '%s' "$1"; fi; }
# (text is gone through as bytes: at a name that is not whole UTF-8 `sort` and `sed` would stop, and say nothing of the rest.
# What is asked for names is asked in UTF-8, or it writes them otherwise)
export LC_ALL=C
U8=en_US.UTF-8
# (names come from extensions, certificates and programs: nothing in them is to move the terminal's cursor or turn the
# writing round. The second half takes out the control characters that UTF-8 writes in two bytes, and the marks of
# direction, until none is left)
ODD=$(printf '\302[\200-\237]') TURN=$(printf '\342\200[\216\217\252-\256]') TURNS=$(printf '\342\201[\246-\251]')
plain() { tr -d '\000-\010\013-\037\177' | sed -e ':a' -e "s/$ODD//g" -e "s/$TURN//g" -e "s/$TURNS//g" -e 'ta'; }

looked=0 found=0 blind=0
# row LEVEL NAME LINE [MORE …]
row() {
  looked=$((looked + 1))
  case $1 in
    bad) mark=$(t '危险' 'DANGER') color=31 found=$((found + 1)) ;;
    warn) mark=$(t '注意' 'LOOK  ') color=33 found=$((found + 1)) ;;
    none) mark=$(t '没查' '?     ') color=2 blind=$((blind + 1)) ;;
    *) mark=$(t '正常' 'ok    ') color=32 ;;
  esac
  if [ -t 1 ]; then printf '\n  \033[%sm%s\033[0m  \033[1m%s\033[0m  %s\n' "$color" "$mark" "$2" "$3"
  else printf '\n  %s  %s  %s\n' "$mark" "$2" "$3"; fi
  shift 3
  for more in "$@"; do [ -n "$more" ] && printf '%s\n' "$more" | plain | sed '/^$/d; s/^/        /'; done
}
lines() { printf '%s\n' "$1" | sed '/^$/d' | wc -l | tr -d ' '; }

SUPPORT="$HOME/Library/Application Support"
# (a browser's folder of profiles | its program's name. One that is not here, or that runs with another folder, is found
# by what it says of itself to the system, and is told as not looked at)
BROWSERS='Google/Chrome|Google Chrome
Google/Chrome Beta|Google Chrome Beta
Google/Chrome Dev|Google Chrome Dev
Google/Chrome Canary|Google Chrome Canary
Chromium|Chromium
Microsoft Edge|Microsoft Edge
Microsoft Edge Beta|Microsoft Edge Beta
Microsoft Edge Dev|Microsoft Edge Dev
Microsoft Edge Canary|Microsoft Edge Canary
BraveSoftware/Brave-Browser|Brave Browser
BraveSoftware/Brave-Browser-Beta|Brave Browser Beta
BraveSoftware/Brave-Browser-Nightly|Brave Browser Nightly
Arc/User Data|Arc
Vivaldi|Vivaldi
Comet|Comet
Dia/User Data|Dia
com.operasoftware.Opera|Opera
com.operasoftware.OperaGX|Opera GX'

# What runs and what is in the browsers' folders, asked once. Rows of four, with a tab between them:
#   app NAME BUNDLE yes|no                   a browser that runs; whether its folder is one of those read below
#   read|unread - - NAME                     a folder of a browser; unread: some of it could not be
#   usual|both|maybe own|forced NAME WHERE   an extension that may read the page; in private windows too, or not known
#   title own NAME WHERE                     one that sees no page, but the tabs' titles or what is copied
LOOK='
function run(a) {
  ObjC.import("Foundation");
  const fm = $.NSFileManager.defaultManager, base = a[0] + "/", host = a[1].toLowerCase(), known = a[2].split("\n").map(b => b.split("|"));
  const there = p => fm.fileExistsAtPath(p), out = ["asked"], put = (...l) => { out.push(l.join("\t")); };
  // (what lies in these the system asks the person about first: it is not opened, and is as one that cannot be read)
  const mine = a[0].replace(/\/Library\/Application Support$/, ""), GUARDED = ["Desktop", "Documents", "Downloads", "Library/Mobile Documents", "Library/CloudStorage", "Library/Containers", "Library/Group Containers"].map(d => mine + "/" + d + "/").concat("/Volumes/");
  const shut = p => GUARDED.some(d => p.indexOf(d) === 0);
  const json = p => { if (shut(p)) return null; const s = $.NSString.stringWithContentsOfFileEncodingError(p, 4, null); try { return s.isNil() ? null : JSON.parse(s.js); } catch (e) { return null; } };
  // (null: there, and it cannot be listed)
  const ls = p => { const l = fm.contentsOfDirectoryAtPathError(p, null); return l.isNil() ? (there(p) ? null : []) : ObjC.deepUnwrap(l); };
  const whole = s => String(s).replace(/[\u0000-\u001f\u007f-\u009f\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, "").replace(/[\ud800-\udfff]/gu, "?");
  const clean = s => Array.from(whole(s)).slice(0, 60).join("");
  // (whether one of these patterns takes in the page: every site, a part of the name with a star before it, or the name)
  const takes = l => (l || []).some(x => {
    if (x === "<all_urls>") return true;
    const m = /^(\*|https?\*?):\/\/([^\/]*)/.exec(x), h = m && m[2].toLowerCase().replace(/:(\d+|\*)$/, "");
    return !!m && (h === "*" || h === host || (h.slice(0, 2) === "*." && (host === h.slice(2) || host.endsWith(h.slice(1)))));
  });
  const word = x => (typeof x === "string" ? x : Object.keys(x)[0]);
  // (what reads a page with no site named, the debugger and what takes a picture of it; and what sees a title or a copy)
  const READS = ["debugger", "pageCapture", "tabCapture", "desktopCapture"], SEES = ["tabs", "history", "sessions", "clipboardRead"];
  const folders = Object.create(null);  // (a folder of a browser: whether all of it was read)
  for (const [dir, name] of known) {
    const root = base + dir, inside = ls(root);
    let all = inside !== null, n = 0;
    for (const prof of [""].concat(inside || [])) {
      const at = prof ? root + "/" + prof : root, files = ["/Preferences", "/Secure Preferences"].map(f => at + f).filter(there);
      if (prof && !files.length && ls(at) === null && /^(Default|Guest Profile|Profile \d+)$/.test(prof)) all = false;
      if (!files.length) continue;
      n++;
      const [plain, safe] = ["/Preferences", "/Secure Preferences"].map(f => json(at + f) || {});
      // (a list that is there and was not read is told as that: it is not an empty one)
      if (files.some(f => !json(f))) all = false;
      const rows = Object.assign({}, (plain.extensions || {}).settings, (safe.extensions || {}).settings);
      const who = name + " · " + clean(((plain.profile || {}).name) || prof || "Default");
      for (const id of Object.keys(rows)) {
        const x = rows[id], may = x.active_permissions || x.granted_permissions || {}, off = x.disable_reasons;
        // (5 and 10: the browser’s own parts)
        if (x.location === 5 || x.location === 10 || !x.path || (Array.isArray(off) ? off.length : off) || x.state === 0) continue;
        const api = (may.api || []).map(word), by = api.filter(p => READS.includes(p)), sees = api.filter(p => SEES.includes(p));
        const reads = takes(may.explicit_host) || takes(may.scriptable_host) || by.length;
        if (!reads && !sees.length) continue;
        const home = x.path[0] === "/" ? x.path : at + "/Extensions/" + x.path;
        const m = x.manifest || json(home + "/manifest.json") || {};
        let say = m.name || id;
        const key = /^__MSG_(.+)__$/.exec(say);
        if (key) {
          const words = json(home + "/_locales/" + (m.default_locale || "en") + "/messages.json") || {};
          const hit = Object.keys(words).find(k => k.toLowerCase() === key[1].toLowerCase());
          say = hit ? words[hit].message : id;
        }
        const more = reads ? by : sees;
        put(!reads ? "title" : x.incognito ? "both" : "usual", x.location === 7 || x.location === 9 ? "forced" : "own", clean(say) + (more.length ? " [" + more.join(", ") + "]" : ""), who);
      }
    }
    if (n || !all) { folders[root] = all; put(all ? "read" : "unread", "-", "-", name); }
  }
  const fox = base + "Firefox", kept = ls(fox + "/Profiles");
  if (kept === null || kept.length) {
    let all = kept !== null, n = 0;
    // (a profile of one’s own choosing, somewhere else)
    const ini = $.NSString.stringWithContentsOfFileEncodingError(fox + "/profiles.ini", 4, null);
    if (!ini.isNil() && /^IsRelative=0/m.test(ini.js)) all = false;
    for (const prof of kept || []) {
      const at = fox + "/Profiles/" + prof;
      if (!there(at + "/extensions.json")) { if (ls(at) === null || there(at + "/prefs.js")) all = false; continue; }
      n++;
      const list = json(at + "/extensions.json");
      if (!list) { all = false; continue; }
      const given = there(at + "/extension-store-permissions") ? null : json(at + "/extension-preferences.json");
      for (const x of list.addons || []) {
        if (x.type !== "extension" || !x.active || /^app-(builtin|system)/.test(x.location)) continue;
        // (what it was given besides, private windows among that, is in that file alone)
        if (!given) all = false;
        const more = (given || {})[x.id] || {}, own = x.userPermissions || {}, api = (own.permissions || []).concat(more.permissions || []);
        const reads = takes((own.origins || []).concat(more.origins || [], api.filter(p => /:|</.test(p)))), sees = api.filter(p => SEES.includes(p));
        if (!reads && !sees.length) continue;
        put(!reads ? "title" : !given ? "maybe" : api.includes("internal:privateBrowsingAllowed") ? "both" : "usual", "own", clean((x.defaultLocale || {}).name || x.id) + (reads ? "" : " [" + sees.join(", ") + "]"), "Firefox");
      }
    }
    if (n || !all) { folders[fox] = all; put(all ? "read" : "unread", "-", "-", "Firefox"); }
  }
  // (the browsers that run: what says of itself that it opens https, or has a name that is known. Two that say so are none)
  const seen = {};
  for (const l of a[3].split("\n")) {
    const m = /^\s*\d+ (\/.*?\.app)\/Contents\/MacOS\/(.*)$/.exec(l);
    if (!m || m[1].indexOf(".app/") > 0 || / --(type=|headless)/.test(l)) continue;
    const name = m[1].split("/").pop().slice(0, -4);
    if (["VLC", "iTerm", "iTerm2"].includes(name)) continue;
    const row = known.find(b => b[1] === m[2] || m[2].indexOf(b[1] + " -") === 0), isFox = /^firefox( |$)/.test(m[2]) && /^Firefox/.test(name);
    if (!row && !/^firefox( |$)/.test(m[2]) && name !== "Safari") {
      const told = shut(m[1]) ? $() : $.NSDictionary.dictionaryWithContentsOfFile(m[1] + "/Contents/Info.plist"), t = told.isNil() ? [] : ObjC.deepUnwrap(told.objectForKey("CFBundleURLTypes")) || [];
      // (one that says nothing of itself is not known to be none; a command that only names such a path is no application)
      if (told.isNil() ? / (\/|-\w)/.test(m[1]) : ![].concat(...t.map(x => x.CFBundleURLSchemes || [])).some(x => String(x).toLowerCase() === "https")) continue;
    }
    const away = / --?(?:user-data-dir|profile)[= ](.*?)\/?(?= --?[a-z]|$)/.exec(m[2]);
    const at = away ? away[1].replace(/^(.*\/Firefox)\/Profiles\/[^\/]*$/, "$1") : row ? base + row[0] : isFox ? fox : "";
    put("app", clean(name) + (away && !(at in folders) ? " --" : ""), m[1], folders[at] ? "yes" : "no");
  }
  return out.join("\n");
}'
# (those that run and were not read, by their names; "a folder of its own": started with one that this does not know)
away() { printf '%s\n' "$ROWS" | awk -F'\t' -v own="$(t '（另一个资料目录）' ' (with a folder of its own)')" '$1 == "app" && $4 == "no" { sub(/ --$/, own, $2); print $2 }' | sort -u; }
# (the names of those that were)
known() { printf '%s\n' "$ROWS" | awk -F'\t' '$1 == "read" { print $4 }' | sort -u | awk -v by="$(t '、' ', ')" '{ s = s (NR > 1 ? by : "") $0 } END { print s }'; }
# ours pid: the numbers of what runs of a browser that runs, its helpers too; ours line: how each itself was started
ours() { printf '%s\n' "$ROWS" | awk -F'\t' '$1 == "app" { print $3 }' | sort -u | while IFS= read -r app; do printf '%s\n' "$MINE" | app="$app/" awk -v of="$1" '{ pid = $1; line = $0; sub(/^ *[0-9]+ /, "", line) } index(line, ENVIRON["app"] (of == "pid" ? "" : "Contents/MacOS/")) == 1 { print (of == "pid" ? pid : line) }'; done; }

# (what a browser is shown may be another than what is shown here: it goes by the proxy, this does not)
# timed N COMMAND…: ended after N seconds (macOS has no `timeout`)
timed() {
  if command -v perl >/dev/null 2>&1; then perl -e 'alarm shift; exec @ARGV or exit 1' "$@"; else shift; "$@"; fi
}
certificate() {
  name=$(t '证书' 'Certificate')
  case $AT in
    http://127.0.0.1:*) return ;;
    https://*) ;;
    '') row none "$name" "$(t '不知道 Sturnus 的地址' 'Sturnus’s address is not known')"; return ;;
    *) row warn "$name" "$(t '这个地址没有用 https，没有证书能证明对面是谁' 'This address is not https: no certificate shows who is at the other end')"; return ;;
  esac
  look=$(t "在浏览器的地址栏里点开证书对一下，SHA-256 指纹应该是：
$PRINT" "Open the certificate from the browser’s address bar and compare. Its SHA-256 fingerprint should be:
$PRINT")
  # (a line that cannot be had is not waited for: what follows has no end of its own)
  if ! nc -z -G 5 -w 5 "$HOST" "$PORT" >/dev/null 2>&1; then
    row none "$name" "$(t '从这里直接连不上 Sturnus：没连着 Tailscale，或者要经过代理才出得去' 'Sturnus is not reached from here: Tailscale is off, or one gets out by a proxy alone')" "$look"
    return
  fi
  got=$(echo | timed 15 openssl s_client -connect "$HOST:$PORT" -servername "$HOST" 2>/dev/null |
    openssl x509 -noout -issuer -fingerprint -sha256 2>/dev/null)
  print=$(printf '%s\n' "$got" | sed -n 's/^.*Fingerprint=//p')
  by=$(printf '%s\n' "$got" | sed -n 's/^issuer= *//p')
  if [ -z "$print" ] || [ -z "$PRINT" ]; then
    row none "$name" "$(t '没能和 Sturnus 那边的对上' 'Could not be held against the one Sturnus has')" "$by"
  elif [ "$print" != "$PRINT" ]; then
    row bad "$name" "$(t '不是 Sturnus 的那张：中间有东西拆开了 https，看得到全部内容' 'Not the one Sturnus has: something in between opens https and sees everything')" \
      "$(t "这里看到的签发者：$by" "Issued here by: $by")" \
      "$(t '多半是公司的安全软件，或者抓包工具。别在这台电脑上看要紧的内容。' 'Most often a company’s security software, or a capture tool. Read nothing that matters on this computer.')"
  elif [ "$PROXY" = no ] && [ "$ROOTS" = no ]; then
    row ok "$name" "$(t '这里连过去拿到的就是 Sturnus 那张；系统里没有代理，也没有另装的根证书' 'Asked from here it is the one Sturnus has; the system has no proxy, and no root certificate was added')"
  else
    row none "$name" "$(t '这条命令拿到的是对的；浏览器拿到的可能不同，因为有代理或另装的根证书，或者没查到有没有' 'This command is shown the right one. The browser may be shown another: there is a proxy or an added root certificate, or that is not known')" "$look"
  fi
}

line() {
  name=$(t '连着 Sturnus 的程序' 'Who is connected')
  case $AT in http://127.0.0.1:*) return ;; '') row none "$name" "$(t '不知道 Sturnus 的地址' 'Sturnus’s address is not known')"; return ;; esac
  ips=$(dscacheutil -q host -a name "$HOST" 2>/dev/null | sed -n 's/^ip[v6]*_address: *//p' | tr '\n' ' ')
  held=$(LC_ALL=$U8 lsof -nP -iTCP:"$PORT" -sTCP:ESTABLISHED -Fcn 2>/dev/null | awk -v ips="$ips" -v port=":$PORT" -v pids="$(printf '%s ' $PIDS)" '
    BEGIN { n = split(ips, a, " "); for (i = 1; i <= n; i++) ours[a[i]] = 1; n = split(pids, b, " "); for (i = 1; i <= n; i++) known[b[i]] = 1 }
    /^p/ { own = (substr($0, 2) in known) }
    /^c/ { c = substr($0, 2); if (c ~ /^(Safari|com\.apple\.WebKi)/) own = 1 }
    /^n/ { at = index($0, "->"); if (!at) next; to = substr($0, at + 2); sub(port "$", "", to); gsub(/[][]/, "", to); if (to in ours) print (own ? "+" : "-") c }' | sort -u)
  other=$(printf '%s\n' "$held" | sed -n 's/^-//p')
  if [ -z "$held" ]; then
    row none "$name" "$(t '现在没有：先在浏览器里开着 Sturnus，再运行一次' 'Nobody now: open Sturnus in the browser, then run this once more')"
  elif [ -n "$other" ]; then
    row warn "$name" "$(t '不全是浏览器' 'Not browsers alone')" "$other" \
      "$(t '浏览器的内容可能是经它转的。认不出是什么，就先别用这台电脑看。' 'What the browser shows may go through it. If you do not know it, do not read here.')"
  else
    row ok "$name" "$(t '只看到浏览器，没看到别的程序在中间' 'The browser alone; no other program seen in between')"
  fi
}

proxy() {
  name=$(t '系统代理' 'Proxy')
  now=$(scutil --proxy 2>/dev/null)
  PROXY=''
  if [ -z "$now" ]; then row none "$name" "$(t '没查到' 'Not known')"; return; fi
  on=''
  for kind in HTTPS SOCKS HTTP; do
    if printf '%s\n' "$now" | grep -qE "^ *${kind}Enable : 1"; then
      on="$on$kind $(printf '%s\n' "$now" | sed -n "s/^ *${kind}Proxy : //p"):$(printf '%s\n' "$now" | sed -n "s/^ *${kind}Port : //p")
"
    fi
  done
  if printf '%s\n' "$now" | grep -qE '^ *ProxyAutoConfigEnable : 1'; then
    on="$on$(t '自动配置' 'Automatic') $(printf '%s\n' "$now" | sed -n 's/^ *ProxyAutoConfigURLString : //p')"
  fi
  if printf '%s\n' "$now" | grep -qE '^ *ProxyAutoDiscoveryEnable : 1'; then
    on="$on
$(t '自动发现代理（由所在的网络指定）' 'Found by itself: the network one is on names it')"
  fi
  if [ -n "$on" ]; then
    PROXY=yes
    row warn "$name" "$(t '开着：浏览器的访问可能经过它' 'On: the browser may go through it')" "$on" \
      "$(t '它看得到你打开了哪个地址。只有同时装了它自己的根证书，才看得到内容（见「根证书」）。' 'It sees which address you open. The content it sees only with a root certificate of its own installed (see there).')"
  else
    PROXY=no
    row ok "$name" "$(t '系统里没有开' 'None in the system’s settings')"
  fi
}

# (by what is in the files a browser has open for writing: a key log is known by its lines, wherever it lies)
keys() {
  name=$(t '密钥记录' 'Key log')
  # (a file in a folder macOS guards is not opened: the system would ask the person first. One that is only being
  # downloaded is no key log. `lsof` writes a name it cannot show with a `\`: such a one is not found by it)
  files=''
  [ -n "$PIDS" ] && files=$(LC_ALL=$U8 lsof -nP -p "$(printf '%s\n' "$PIDS" | paste -s -d , -)" -Fatn 2>/dev/null | awk '/^f/ { a = ""; t = "" } /^a/ { a = $0 } /^t/ { t = $0 } /^n\// && a ~ /[uw]/ && (t == "" || t ~ /REG|FIFO/) { print substr($0, 2) }' | sort -u | grep -vE '\.(crdownload|part|download|opdownload)$')
  seen=$(printf '%s\n' "$files" | while IFS= read -r f; do
    case $f in ('') continue ;; ("$HOME/Desktop/"* | "$HOME/Documents/"* | "$HOME/Downloads/"* | "$HOME/Library/Mobile Documents/"* | "$HOME/Library/CloudStorage/"* | "$HOME/Library/Containers/"* | "$HOME/Library/Group Containers/"* | /Volumes/* | *\\*) printf '%s\n' "? $f"; continue ;; esac
    if ! [ -e "$f" ]; then
      # (gone from its folder: nobody else reads it. But a folder that lets nobody in says that of all that is in it)
      d=$f; while ! [ -e "$d" ]; do d=${d%/*}; [ -n "$d" ] || d=/; done
      [ -x "$d" ] || printf '%s\n' "? $f"
      continue
    fi
    if [ -p "$f" ] || ! [ -r "$f" ]; then printf '%s\n' "? $f"
    elif [ -f "$f" ] && { head -c 16384 "$f"; echo; tail -c 16384 "$f"; } 2>/dev/null | grep -aqE '^(CLIENT|SERVER|EXPORTER|EARLY)[A-Z_0-9]* [0-9a-fA-F]{64} [0-9a-fA-F]{32}'; then printf '%s\n' "! $f"; fi
  done)
  logs=$(printf '%s\n' "$seen" | sed -n 's/^! //p')
  shut=$(printf '%s\n' "$seen" | sed -n 's/^? //p')
  n=$(lines "$shut")
  [ "$n" -gt 6 ] && shut="$(printf '%s\n' "$shut" | head -n 6)
$(t "……共 $n 个" "… $n in all")"
  told=$(launchctl getenv SSLKEYLOGFILE 2>/dev/null)
  set_in=$(grep -lE '^[^#]*SSLKEYLOGFILE' "$HOME/.zshenv" "$HOME/.zprofile" "$HOME/.zshrc" "$HOME/.bash_profile" "$HOME/.bashrc" "$HOME/.profile" \
    /etc/zshenv /etc/zprofile /etc/zshrc /etc/profile "$HOME/Library/LaunchAgents/"*.plist /Library/LaunchAgents/*.plist 2>/dev/null)
  if [ -n "$logs" ]; then
    row bad "$name" "$(t '浏览器正在把 https 的密钥写进文件：录下网络的人能解开内容' 'A browser is writing its https keys to a file: whoever records the network can open the content')" "$logs"
  elif [ -n "$told$set_in" ]; then
    row warn "$name" "$(t '设了 SSLKEYLOGFILE：下次打开浏览器就会开始记' 'SSLKEYLOGFILE is set: a browser started after this keeps its keys')" "$told" "$set_in"
  elif [ -z "$files" ]; then
    row none "$name" "$(t '没看到开着的浏览器，查不到它写了哪些文件' 'No browser is seen running, so what it writes cannot be seen')"
  elif [ -n "$shut" ]; then
    row none "$name" "$(t '浏览器在写这些文件，这里没有打开看' 'A browser writes these files, and they were not opened here')" "$shut"
  else
    row ok "$name" "$(t '没有在记' 'None is kept')"
  fi
}

switches() {
  name=$(t '浏览器的启动方式' 'How the browser was started')
  if [ -z "$STARTED" ]; then row none "$name" "$(t '没看到开着的浏览器' 'No browser is seen running')"; return; fi
  odd=$(printf '%s\n' "$STARTED" | awk '{
    while (match($0, / --?(ssl-key-log-file|remote-debugging-port|remote-debugging-pipe|remote-allow-origins|start-debugger-server|marionette|ignore-certificate-errors[a-z-]*|proxy-server|proxy-pac-url|load-extension|host-resolver-rules|log-net-log|disable-web-security)(=[^ ]*)?/)) {
      print substr($0, RSTART + 1, RLENGTH - 1); $0 = substr($0, RSTART + RLENGTH) } }' | sort -u)
  # (turned on in the browser itself, the port for debugging leaves its number here)
  IFS='
'
  for b in $BROWSERS; do [ -f "$SUPPORT/${b%%|*}/DevToolsActivePort" ] && printf '%s\n' "$ROWS" | grep -q "^app	${b#*|}" && odd="$odd
$(t "远程调试开着，或者开过：${b#*|}" "Remote debugging is on, or was: ${b#*|}")"; done
  unset IFS
  if [ -n "$odd" ]; then
    row warn "$name" "$(t '带着会把内容放出去的开关' 'With switches that may let the content out')" "$odd" \
      "$(t '不是你自己加的，就退出浏览器，从程序坞重新打开。' 'If you did not add them, quit the browser and start it from the Dock.')"
  else
    row ok "$name" "$(t '没有带会放出内容的开关' 'No switch that lets content out')"
  fi
}

extensions() {
  name=$(t '扩展' 'Extensions')
  if [ -z "$ROWS" ]; then row none "$name" "$(t '没能读出浏览器的扩展' 'The browsers’ extensions could not be read')"; return; fi
  miss=$(printf '%s\n%s\n' "$(printf '%s\n' "$ROWS" | awk -F'\t' '$1 == "unread" { print $4 }')" "$(away)" | sed '/^$/d' | sort -u)
  list=$(printf '%s\n' "$ROWS" | awk -F'\t' -v en="$SAYS" '$1 ~ /^(usual|both|maybe)$/ { s = $3 "  (" $4 ")"
    if ($1 == "both") s = s (en == "en" ? "  [in private windows too]" : "  [无痕窗口里也开着]")
    if ($1 == "maybe") s = s (en == "en" ? "  [in private windows: not known]" : "  [无痕窗口里开不开，不知道]")
    if ($2 == "forced") s = s (en == "en" ? "  [installed by an administrator]" : "  [管理员装的]"); print s }' | sort -u)
  hint=$(printf '%s\n' "$ROWS" | awk -F'\t' '$1 == "title" { print $3 "  (" $4 ")" }' | sort -u)
  open=$(printf '%s\n' "$ROWS" | grep -cE '^(both|maybe)	')
  n=$(lines "$list")
  said='' also=''
  [ -n "$miss" ] && said=$(t "没查到、或没查全扩展的浏览器：
$miss" "Browsers whose extensions are not, or not all, known:
$miss")
  [ -n "$hint" ] && also=$(t "读不到页面内容，但看得到标签页的标题和地址，或复制的内容：
$hint" "These read no page, but see the titles and addresses of tabs, or what is copied:
$hint")
  if [ "$n" != 0 ]; then
    row warn "$name" "$(t "$n 个读得到 Sturnus 的页面" "$n may read Sturnus’s pages")" "$list" "$also" "$said" \
      "$(if [ "$open" = 0 ] && [ -z "$miss" ]; then t '无痕窗口里它们都不开：在那台电脑上用无痕窗口打开 Sturnus 就行。' 'None of them runs in a private window: open Sturnus in one.'
        else t '不放心的停用；或者在扩展的详情里关掉「在无痕模式下启用」，再用无痕窗口打开 Sturnus。' 'Turn off those you do not trust; or switch off “Allow in Incognito” in their details, and open Sturnus in a private window.'; fi)"
  elif [ -n "$miss" ] || [ -z "$(known)" ] || { [ -z "$hint" ] && printf '%s\n' "$ROWS" | grep -qE '^(usual|both|maybe|title)	'; }; then
    row none "$name" "$(t '没有查全' 'Not all could be looked at')" "$said" "$also"
  elif [ -n "$hint" ]; then
    row warn "$name" "$(t "$(known) 里没有哪个读得到页面内容，但有的看得到标题" "In $(known) none reads the pages, but some see their titles")" "$also"
  else
    row ok "$name" "$(t "$(known) 里没有哪个读得到 Sturnus 的页面" "In $(known) none may read Sturnus’s pages")"
  fi
}

managed() {
  name=$(t '公司管理' 'Management')
  how=''
  told=$(profiles status -type enrollment 2>/dev/null)
  if printf '%s\n' "$told" | grep -qiE 'MDM enrollment: *Yes'; then how="$(t '这台 Mac 登记在公司的设备管理里' 'This Mac is enrolled in a company’s device management')
"; fi
  for f in com.google.Chrome com.microsoft.Edge com.brave.Browser org.mozilla.firefox; do
    [ -e "/Library/Managed Preferences/$f.plist" ] && how="$how$(t '浏览器受策略管理' 'The browser is under a policy'): $f
"
  done
  soft=$(running 'falcond|falcon-sensor|SentinelAgent|sentineld|JamfDaemon|jamf|Zscaler[A-Za-z]*|ZscalerTunnel|netskope[A-Za-z]*|Netskope Client|Forcepoint[A-Za-z ]*|DigitalGuardian|dgagent|Cisco Secure Client[A-Za-z -]*|vpnagentd|kandji-daemon|Kandji Self Service|wdavdaemon|TaniumClient|cbagentd|CbOsxSensorService|CortexXDR|pmd-xdr|Teramind|ActivTrak|VeriatoAgent|InterGuard|hubstaff|Hubstaff|TimeDoctor[A-Za-z0-9 ]*|DeskTime|Kickidler')
  if [ -n "$how$soft" ]; then
    row warn "$name" "$(t '有：公司的软件可能看得到屏幕、文件和网络' 'Yes: a company’s software may see the screen, files and network')" "$how" "$soft" \
      "$(t '它在网页下面一层，Sturnus 做什么都拦不住。要紧的内容别在这台电脑上看。' 'It sits below the page, and nothing Sturnus does keeps it out. Do not read what matters here.')"
  elif [ -z "$PROGRAMS" ] || ! printf '%s\n' "$told" | grep -qi 'MDM enrollment: *No'; then
    row none "$name" "$(t '没查到' 'Not known')"
  else
    row ok "$name" "$(t '没有登记在设备管理里，也没看到常见的公司安全软件' 'Not enrolled, and none of the usual company agents runs')"
  fi
}

roots() {
  name=$(t '根证书' 'Root certificates')
  told=$( (security dump-trust-settings -d; security dump-trust-settings) 2>&1)
  own=$(printf '%s\n' "$told" | sed -n 's/^ *Cert [0-9]*: //p' | sort -u)
  # (asked for the machine's and for one's own: each says how many there are, or that there are none)
  if [ "$(printf '%s\n' "$told" | grep -cE 'Number of trusted certs|No Trust Settings were found')" != 2 ]; then
    ROOTS=''
    row none "$name" "$(t '没查到' 'Not known')" "$own"
  elif [ -n "$own" ]; then
    ROOTS=yes
    row warn "$name" "$(t '另外装了：拿着它的人能冒充任何网站' 'Some were added: whoever holds one can pose as any site')" "$own"
  else
    ROOTS=no
    row ok "$name" "$(t '只有系统自带的' 'Only the system’s own')"
  fi
}

# running PATTERN: the programs that run now whose name is one of these
running() { printf '%s\n' "$PROGRAMS" | grep -xE "$1" | sort -u; }

watchers() {
  if [ -z "$PROGRAMS" ]; then row none "$(t '远程看屏幕、录屏' 'Remote control, recorders')" "$(t '没查到' 'Not known')"; return; fi
  far=$(running 'TeamViewer[A-Za-z_ ]*|AnyDesk|RustDesk|rustdesk|Splashtop[A-Za-z ]*|SRStreamerDaemon|ToDesk[A-Za-z_ ]*|SunloginClient[A-Za-z_ ]*|AweSun[A-Za-z ]*|LogMeIn[A-Za-z ]*|GoToMyPC[A-Za-z ]*|ScreenConnect[A-Za-z ]*|connectwisecontrol[A-Za-z0-9.-]*|bomgar-scc|JumpConnect|Jump Desktop Connect|parsecd|remoting_me2me_host|ARDAgent|screensharingd|ScreensharingAgent')
  name=$(t '远程看屏幕' 'Remote control')
  if [ -n "$far" ]; then
    row warn "$name" "$(t '这些程序开着，别人可能看得到这台电脑的屏幕' 'These run, and somebody may see this computer’s screen')" "$far"
  elif nc -z -w 1 127.0.0.1 5900 >/dev/null 2>&1; then
    row warn "$name" "$(t '系统的「屏幕共享」开着：知道密码的人能看到屏幕' 'The system’s Screen Sharing is on: whoever has the password sees the screen')" \
      "$(t '不用就在「系统设置 → 通用 → 共享」里关掉。' 'Turn it off in System Settings → General → Sharing if you do not use it.')"
  else
    row ok "$name" "$(t '没有开着' 'None runs')"
  fi
  keep=$(running 'Rewind|Rewind Helper|Limitless|screenpipe|OBS|obs|Loom|Loom Helper|CleanShot X|Screen Studio|QuickTime Player|Paste|Maccy|CopyClip[ 0-9]*|Pastebot|PasteNow|Alfred|Raycast|Clipy|Flycut|SogouInput|BaiduIM|BaiduInputMethod|iFlyIME|iFlytekIME|DoubaoIme|DoubaoInput|WeType')
  name=$(t '会记下内容的程序' 'Programs that keep things')
  if [ -n "$keep" ]; then
    row warn "$name" "$(t '这些开着：可能记下屏幕、复制过的内容，或者打的字' 'These run: they may keep the screen, what was copied, or what is typed')" "$keep" \
      "$(t '录屏的先退出；剪贴板工具会留住你从 Sturnus 复制的内容；带云联想的输入法会把打的字发出去，可以换成系统自带的。' 'Quit recorders first. Clipboard tools keep what you copy from Sturnus. An input method with cloud suggestions sends what you type: use the system’s own.')"
  else
    row ok "$name" "$(t '没看到录屏、剪贴板记录或带云联想的输入法' 'No recorder, clipboard keeper or cloud input method seen')"
  fi
}

disk() {
  name=$(t '磁盘加密' 'Disk')
  case $(fdesetup status 2>/dev/null) in
    *'FileVault is On'*) row ok "$name" "$(t '开着' 'Encrypted')" ;;
    *'FileVault is Off'*) row warn "$name" "$(t '没开：拿到这台电脑的人读得出浏览器存下的东西' 'Not encrypted: whoever has this computer can read what the browser kept')" ;;
    *) row none "$name" "$(t '没查到' 'Not known')" ;;
  esac
}

count() { # count FILE SQL; nothing where there is no such file (which `sqlite3` would make)
  [ -f "$1" ] || return
  uri=$(printf '%s' "$1" | sed 's/%/%25/g; s/ /%20/g; s/?/%3f/g; s/#/%23/g')
  sqlite3 -init /dev/null "file:$uri?mode=ro&immutable=1" "$2" 2>/dev/null
}
# (what a browser that runs wrote last lies beside its history until it is put in: looked through as it is. It is told by
# yes, by nothing, or by ? where it could not be read)
late() {
  [ -s "$1-wal" ] || return
  if ! [ -r "$1-wal" ]; then echo '?'; elif grep -qaF "$HOST" "$1-wal" 2>/dev/null; then echo yes; fi
}
traces() {
  name=$(t '留下的记录' 'What is left here')
  case $AT in http://127.0.0.1:*) return ;; '') row none "$name" "$(t '不知道 Sturnus 的地址' 'Sturnus’s address is not known')"; return ;; esac
  IS="like '%//$HOST%' or url like '%//${HOST%%.*}:%'"
  left='' miss=''
  IFS='
'
  for b in $BROWSERS; do
    at="$SUPPORT/${b%%|*}"
    [ -d "$at" ] || continue
    if ! { [ -r "$at" ] && [ -x "$at" ]; }; then miss="$miss${b#*|}
"; continue; fi
    for p in "$at" "$at"/*; do
      [ -d "$p" ] || continue
      if ! [ -x "$p" ]; then miss="$miss${b#*|} · ${p##*/}
"; continue; fi
      [ -f "$p/Preferences" ] || [ -f "$p/History" ] || continue
      h=$(count "$p/History" "select count(*) from urls where url $IS")
      d=$(count "$p/History" "select count(distinct id) from downloads_url_chains where url $IS")
      w=$(late "$p/History")
      if [ -d "$p/Network" ] && ! [ -x "$p/Network" ]; then miss="$miss${b#*|} · ${p##*/}
"; fi
      jar="$p/Network/Cookies"; [ -f "$jar" ] || jar="$p/Cookies"
      c=$(count "$jar" "select count(*) from cookies where host_key = '$HOST'")
      [ "$(late "$jar")" = yes ] && c=1
      { [ -f "$p/History" ] && { [ -z "$h" ] || [ -z "$d" ] || [ "$w" = '?' ]; }; } || { [ -f "$jar" ] && [ -z "$c" ]; } && miss="$miss${b#*|} · ${p##*/}
"
      s=$(grep -rlaF "$HOST" "$p/Local Storage/leveldb" "$p/Session Storage" "$p/Sessions" 2>/dev/null | wc -l | tr -d ' ')
      ls "$p/IndexedDB" 2>/dev/null | grep -qF "$HOST" && s=1
      if [ "${h:-0}" != 0 ] || [ "${d:-0}" != 0 ] || [ "$s" != 0 ] || [ "$w" = yes ] || [ "${c:-0}" != 0 ]; then
        left="$left${b#*|} · ${p##*/}: $(t "历史记录 ${h:-?} 条$([ "$w" = yes ] && echo '（还有刚打开的）')，下载 ${d:-?} 个，登录$([ "${c:-0}" = 0 ] && echo 没留 || echo 还在)，页面存的数据$([ "$s" = 0 ] && echo 没有 || echo 有)" "${h:-?} in the history$([ "$w" = yes ] && echo ' (and what was opened just now)'), ${d:-?} downloads, sign-in: $([ "${c:-0}" = 0 ] && echo none || echo kept), page data: $([ "$s" = 0 ] && echo none || echo some)")
"
      fi
    done
  done
  for p in "$SUPPORT/Firefox/Profiles/"*; do
    [ -f "$p/places.sqlite" ] || continue
    h=$(count "$p/places.sqlite" "select count(*) from moz_places where url $IS")
    w=$(late "$p/places.sqlite")
    c=$(count "$p/cookies.sqlite" "select count(*) from moz_cookies where host = '$HOST'")
    [ "$(late "$p/cookies.sqlite")" = yes ] && c=1
    s=$(ls "$p/storage/default" 2>/dev/null | grep -cF "$HOST")
    [ -f "$p/cookies.sqlite" ] || c=0
    { [ -z "$h" ] || [ -z "$c" ] || [ "$w" = '?' ]; } && miss="${miss}Firefox
"
    { [ "${h:-0}" != 0 ] || [ "$w" = yes ] || [ "${c:-0}" != 0 ] || [ "$s" != 0 ]; } && left="${left}Firefox: $(t "历史记录 ${h:-?} 条$([ "$w" = yes ] && echo '（还有刚打开的）')，登录$([ "${c:-0}" = 0 ] && echo 没留 || echo 还在)，页面存的数据$([ "$s" = 0 ] && echo 没有 || echo 有)" "${h:-?} in the history$([ "$w" = yes ] && echo ' (and what was opened just now)'), sign-in: $([ "${c:-0}" = 0 ] && echo none || echo kept), page data: $([ "$s" = 0 ] && echo none || echo some)")
"
  done
  unset IFS
  c=$(cat "$HOME/.zsh_history" "$HOME/.bash_history" "$HOME/.zsh_sessions/"*.history "$HOME/.local/share/fish/fish_history" 2>/dev/null | grep -caF "$HOST")
  [ "${c:-0}" != 0 ] && left="$left$(t "终端的命令历史 $c 条" "$c in the terminal’s history")
"
  if [ -d "$SUPPORT/Firefox/Profiles" ] && ! { [ -r "$SUPPORT/Firefox/Profiles" ] && [ -x "$SUPPORT/Firefox/Profiles" ]; }; then miss="${miss}Firefox
"; fi
  miss=$(printf '%s\n%s\n' "$miss" "$(away)" | sed '/^$/d' | sort -u)
  for f in "$HOME/.zsh_history" "$HOME/.bash_history" "$HOME/.local/share/fish/fish_history"; do
    if [ -e "$f" ] && ! [ -r "$f" ]; then miss="$miss
$(t '终端的命令历史' 'The terminal’s history')"; fi
  done
  miss=$(printf '%s\n' "$miss" | sed '/^$/d' | sort -u)
  [ -z "$ROWS" ] && miss=$(t '不知道开着哪些浏览器' 'Which browsers run is not known')
  [ -n "$miss" ] && miss=$(t "没查到的：
$miss" "Not looked at:
$miss")
  if [ -z "$left$miss" ] && [ -z "$(known)" ]; then
    row none "$name" "$(t '没找到浏览器的资料' 'No browser’s folder was found')"
  elif [ -n "$left" ]; then
    row warn "$name" "$(t '这台电脑上找得到 Sturnus 的地址' 'Sturnus’s address is to be found on this computer')" "$left" "$miss" \
      "$(t '历史记录里有地址和页面标题，没有会话内容。要清：浏览器的「清除浏览数据」，或者在历史记录里搜这个地址删掉；以后用无痕窗口打开。' 'The history has the address and page titles, not what sessions said. To clear it: “Clear browsing data”, or search the history for the address and delete it. Use a private window from now on.')" \
      "$(t '浏览器登录着账号、开着同步的话，历史记录也会到那个账号里。' 'With the browser signed in and syncing, the history goes to that account too.')"
  elif [ -n "$miss" ]; then
    row none "$name" "$(t '没有查全' 'Not all could be looked at')" "$miss"
  else
    row ok "$name" "$(t "$(known) 和终端的历史里没有 Sturnus 的地址" "Sturnus’s address is not in the history of $(known) or the terminal")"
  fi
}

# (it has settings, certificates and permissions of its own, that are not looked at here)
firefox() {
  [ -d "$SUPPORT/Firefox/Profiles" ] || printf '%s\n' "$ROWS" | grep -qi '^app	firefox' || return
  row none Firefox "$(t '它自己的代理设置、证书和扩展的临时授权没查' 'Its own proxy, certificates and permissions given for a time are not looked at')" \
    "$(t '要用它打开 Sturnus，先看「设置 → 网络设置」，再在地址栏里核对证书。' 'To open Sturnus in it, look at Settings → Network Settings first, and at the certificate from the address bar.')"
}

main() {
  if [ "$(uname -s)" != Darwin ]; then
    t '这条命令现在只查 macOS。别的系统，按 Sturnus「设置 → 访问」里列的几条自己看。' 'This looks at macOS only. Elsewhere, go by the list in Sturnus, Settings → Access.'
    echo
    exit 1
  fi
  HOST=${AT#*://} PORT=${AT##*:}
  HOST=${HOST%:*}
  PROGRAMS=$(LC_ALL=$U8 ps -axo comm= 2>/dev/null | sed 's|.*/||')
  # (one’s own programs with how each was started; of the browsers, not one that shows no window)
  MINE=$(LC_ALL=$U8 ps -xww -o pid=,command= 2>/dev/null)
  ROWS=$(LC_ALL=$U8 osascript -l JavaScript -e "$LOOK" "$SUPPORT" "$HOST" "$BROWSERS" "$(printf '%s\n' "$MINE" | grep -E '^ *[0-9]+ /.*\.app/Contents/MacOS/' | grep -vE -e ' --(type=|headless)')" 2>/dev/null)
  STARTED=$(ours line | grep -vE -e ' --(type=|headless)')
  PIDS=$(ours pid | sort -un)
  printf '\n%s\n' "$(t '查这台电脑：打开 Sturnus 时，内容会不会从这里漏出去' 'This computer, looked over: may what Sturnus shows get out from here')"
  printf '%s\n' "$(t '只读，不改任何东西；结果只显示在这里。' 'It only reads, and what it finds is shown here alone.')"
  proxy; roots; certificate; line; keys; switches; extensions; firefox; managed; watchers; disk; traces
  printf '\n%s\n' "$(t "查了 $looked 项：$found 项要看一下，$blind 项没查到。" "$looked things looked at: $found to look into, $blind not known.")"
  printf '%s\n\n' "$(t '没查 Safari 的扩展和历史（系统不让终端看），也查不到摄像头拍屏幕这类事。' 'Not looked at: Safari’s extensions and history (the system keeps them from a terminal), and nobody can tell from here whether a camera is on the screen.')"
}
main </dev/null

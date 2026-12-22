#!/bin/sh
# Seluruh aplikasi, termasuk proses mesin webnya, di CPU tiruan setara Atom N455 (SSSE3, tanpa SSE4.1 dan AVX).
set -u
OUT=$PWD/shots; W=$(mktemp -d); mkdir -p "$W/www" "$W/data"
export DISPLAY=:8 HOME=$W XDG_RUNTIME_DIR=$W MADIFY_DATA=$W/data NO_AT_BRIDGE=1
Q="qemu-x86_64 -cpu Conroe"
for p in $(find /usr/lib -path '*webkit2gtk-4.1/WebKit*Process'); do
  mv "$p" "$p.asli"; printf '#!/bin/sh\nexec %s %s.asli "$@"\n' "$Q" "$p" > "$p"; chmod +x "$p"
done
echo '{"welcomed": true}' > "$W/data/pengaturan.json"
cat > "$W/www/index.html" <<'H'
<!doctype html><title>CPU lama</title><h1>Halo dari CPU lama</h1><canvas id=c width=200 height=80></canvas>
<script>const g = c.getContext('2d'); g.fillStyle = 'teal'; g.arc(60, 40, 30, 0, 7); g.fill();
let s = 0; for (let i = 0; i < 2e5; i++) s += Math.floor(i / 3.7);
fetch('/lapor?wasm=' + typeof WebAssembly + '&jumlah=' + (s > 0));</script>
H
(cd "$W/www" && python3 -u -m http.server 8097 > "$W/web.log" 2>&1) &
Xvfb :8 -screen 0 1024x600x24 > /dev/null 2>&1 &
sleep 2; icewm > /dev/null 2>&1 & sleep 1
$Q /usr/bin/madify "http://127.0.0.1:8097/" > "$OUT/old-app.log" 2>&1 & APP=$!
for i in $(seq 60); do grep -q 'lapor?wasm=undefined&jumlah=true' "$W/web.log" && break; sleep 3; done
sleep 5; import -window root "$OUT/30-cpu-lama.png"
cat "$W/web.log"; ps -eo args | grep -c 'qemu.*WebKit.*asli'
kill -0 $APP || { echo "GAGAL: aplikasi mati"; exit 1; }
kill -TERM $APP
grep -q 'lapor?wasm=undefined&jumlah=true' "$W/web.log" || { echo "GAGAL: halaman tidak jalan di CPU lama"; exit 1; }
echo "ok: aplikasi dan halaman jalan di CPU lama"

#!/bin/sh
# Pasang paketnya, jalankan di layar maya seukuran netbook dengan IceWM (pengelola jendela antiX), lalu potret.
set -u
OUT=$PWD/shots; W=$(mktemp -d); mkdir -p "$OUT" "$W/www" "$W/data"
export DISPLAY=:9 HOME=$W XDG_RUNTIME_DIR=$W MADIFY_DATA=$W/data MADIFY_HEMAT=1 NO_AT_BRIDGE=1
bad=0
ok() { if [ "$1" = 0 ]; then echo "ok: $2"; else echo "GAGAL: $2"; echo "::error title=ui::$2"; bad=1; fi; }
shot() { import -window root "$OUT/$1.png"; }
key() { xdotool key --clearmodifiers "$@"; sleep 1; }
go() { key ctrl+l; xdotool type --delay 15 "$1"; key Return; sleep 3; }
log() { grep -q "$1" "$W/web.log"; }

cat > "$W/www/index.html" <<'H'
<!doctype html><title>Uji</title><h1>Halo dari WebKitGTK</h1><p>cari kata ini</p>
<p><a id=n target=_blank href="/dua.html">tab baru</a> <a id=d href="/berkas.zip">unduh</a></p>
<video id=v muted autoplay controls width=200 src=/uji.webm></video>
<script>v.onended = () => fetch('/lapor?video=selesai');
fetch('/lapor?h264=' + v.canPlayType('video/mp4; codecs="avc1.42E01E, mp4a.40.2"') + '&mse=' + (window.MediaSource && MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E"')));
fetch('/lapor?wasm=' + typeof WebAssembly + '&gelap=' + matchMedia('(prefers-color-scheme: dark)').matches + '&lebar=' + innerWidth);
fetch('http://doubleclick.net:8099/iklan', {mode: 'no-cors'}).then(() => fetch('/lapor?iklan=lolos'), () => fetch('/lapor?iklan=blokir'))</script>
H
echo '<!doctype html><title>Halaman dua</title><h1>Halaman kedua</h1>' > "$W/www/dua.html"
gst-launch-1.0 -q videotestsrc num-buffers=45 ! video/x-raw,width=200,height=120,framerate=30/1 ! vp8enc ! webmmux ! filesink location="$W/www/uji.webm"
head -c 300000 /dev/urandom > "$W/www/berkas.zip"
echo "127.0.0.1 doubleclick.net" >> /etc/hosts
(cd "$W/www" && python3 -u -m http.server 8099 > "$W/web.log" 2>&1) &
Xvfb :9 -screen 0 1024x600x24 > /dev/null 2>&1 &
sleep 2; icewm > /dev/null 2>&1 & sleep 2

madify > "$W/app.log" 2>&1 & sleep 3; shot 01-sambutan
kill -TERM $!; wait $!; ok $? "SIGTERM menutup dengan rapi"
python3 - "$W/data/pengaturan.json" <<'P'
import json, sys, os
p = sys.argv[1]; d = json.load(open(p)) if os.path.exists(p) else {}
json.dump({**d, 'welcomed': True}, open(p, 'w'))
P
madify > "$W/app.log" 2>&1 & APP=$!; sleep 4; shot 02-beranda
go "http://127.0.0.1:8099/"; sleep 3; shot 03-halaman
log 'lapor?wasm=undefined'; ok $? "WebAssembly mati di proses halaman"
log 'video=selesai'; ok $? "video WebM diputar sampai habis"
log 'h264=probably&mse=true'; ok $? "H.264 didukung"
log 'iklan=blokir'; ok $? "iklan diblokir"
key ctrl+f; xdotool type "kata"; sleep 1; shot 04-cari; key Escape
madify "http://127.0.0.1:8099/dua.html"; ok $? "jendela kedua menyerahkan alamatnya"
sleep 3; log 'GET /dua.html'; ok $? "alamat dari luar terbuka"
key ctrl+t; xdotool type "halo"; sleep 1; shot 05-saran; key Escape
go "http://127.0.0.1:8099/berkas.zip"; sleep 2; key ctrl+j; sleep 1; shot 06-unduhan
find "$W" -name berkas.zip -size +290k -not -path '*/www/*' | grep -q .; ok $? "unduhan tersimpan utuh"
go "madify://settings"; shot 07-pengaturan
go "http://tidak-ada.invalid/"; sleep 2; shot 08-galat
go "http://127.0.0.1:8098/hidup.html"; sleep 1
(cd "$W/www" && cp dua.html hidup.html && python3 -u -m http.server 8098 > "$W/web2.log" 2>&1) & sleep 1
key F5; sleep 2; grep -q "GET /hidup.html" "$W/web2.log"; ok $? "coba lagi memakai alamat yang gagal"
go "https://self-signed.badssl.com/"; sleep 4; shot 12-sertifikat
go "https://en.wikipedia.org/wiki/Netbook"; sleep 8; shot 13-situs
key ctrl+equal; key ctrl+equal; sleep 1; shot 14-zoom; key ctrl+0
key F11; sleep 1; shot 09-penuh; key F11
key ctrl+shift+o; shot 10-bookmark
xdotool mousemove 870 192 click 1; sleep 1; xdotool type "Contoh"; sleep 1; shot 15-dialog; key Escape; sleep 1
key ctrl+l; xdotool type "http://127"; sleep 1; shot 16-saran; key Escape
xdotool mousemove 350 22 mousedown 1 mousemove 300 22 mousemove 120 22 mouseup 1; sleep 1; shot 17-geser-tab
xdotool mousemove 120 22 click 3; sleep 1; shot 18-menu-tab; key Escape
xdotool mousemove 954 18 click 1; sleep 2; shot 19-jendela
# tombol menu ada di ujung kanan bilah alamat
xdotool mousemove ${MENU:-1000 60} click 1; sleep 1; shot 11-menu; key Escape
go "http://127.0.0.1:8099/"; ps -eo rss,comm --sort=-rss | head -8 > "$OUT/memori.txt"
key ctrl+q; kill -0 $APP 2>/dev/null && kill -TERM $APP; wait $APP; ok $? "keluar dengan rapi"
cp "$W/app.log" "$W/web.log" "$OUT/"
ls "$W/data" > "$OUT/data.txt"

# buka lagi: tema gelap, bahasa Mandarin, dan sesi yang dipulihkan
python3 - "$W/data/pengaturan.json" <<'P'
import json, sys
d = json.load(open(sys.argv[1])); json.dump({**d, 'mode': 1, 'lang': 3}, open(sys.argv[1], 'w'))
P
madify > "$W/app2.log" 2>&1 & APP=$!; sleep 4; shot 20-dibuka-lagi
key ctrl+t; go "http://127.0.0.1:8099/"; sleep 2; shot 21-gelap; log 'gelap=true'; ok $? "halaman tahu temanya gelap"
kill -TERM $APP; wait $APP
madify --private > "$W/app3.log" 2>&1 & APP=$!; sleep 4; shot 22-privat; kill -TERM $APP; wait $APP; ok $? "jendela privat"
cp "$W/app2.log" "$W/app3.log" "$OUT/"
exit $bad

#!/usr/bin/env python3
"""Demo/simulator: spelers in twee teams die over Balls & Arrows (Lelystad) lopen, via CoT TCP (8088).
Met markers, een noodmelding en chat. Voor screenshots en om de server te testen zonder telefoons.
   python3 scripts/demo.py [host:poort] [seconden]
Daarnaast: python3 scripts/demo.py --pmr bestand.cu8   maakt een synthetisch PMR446-signaal (rtl_sdr-formaat).
En:        python3 scripts/demo.py --mesh 127.0.0.1:4403  nagebootste Meshtastic-node (TCP-API) met twee T1000-E-trackers
           en een telefoon met de ATAK-plugin; skirmtak verbindt met [[meshtastic]] source = "tcp://127.0.0.1:4403"."""
import math, random, socket, sys, threading, time, datetime, struct

LAT, LON = 52.52905, 5.52870  # midden van het veld (Balls & Arrows, Lelystad)


def ts(plus=0):
    t = datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(seconds=plus)
    return t.strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"


def event(uid, typ, lat, lon, detail, stale=120, how="m-g"):
    return (f'<event version="2.0" uid="{uid}" type="{typ}" how="{how}" time="{ts()}" start="{ts()}" stale="{ts(stale)}">'
            f'<point lat="{lat:.7f}" lon="{lon:.7f}" hae="0" ce="5" le="5"/><detail>{detail}</detail></event>')


def speler(addr, naam, team, rol, duur, extra=None):
    host, port = addr.split(":")
    s = socket.create_connection((host, int(port)))
    uid = f"ANDROID-demo-{naam}"
    hoek, r = random.uniform(0, 2 * math.pi), random.uniform(0.0002, 0.0005)
    lat0 = LAT + (0.00025 if team == "Blue" else -0.00025)
    eind = time.time() + duur
    stap = 0
    while time.time() < eind:
        hoek += random.uniform(0.05, 0.25)
        lat = lat0 + r * math.sin(hoek)
        lon = LON + 1.3 * r * math.cos(hoek)
        d = (f'<takv device="Pixel 8" platform="ATAK-CIV" os="34" version="5.6.0"/><contact callsign="{naam}" endpoint="*:-1:stcp"/>'
             f'<__group name="{team}" role="{rol}"/><track course="{(math.degrees(hoek) + 90) % 360:.0f}" speed="1.4"/>')
        s.sendall(event(uid, "a-f-G-U-C", lat, lon, d).encode())
        if extra and stap in extra:
            for x in extra[stap](uid, naam, lat, lon):
                s.sendall(x.encode())
        stap += 1
        time.sleep(1)
    s.close()


def chat(uid, naam, tekst):
    mid = random.randint(1, 1 << 30)
    d = (f'<__chat parent="RootContactGroup" groupOwner="false" messageId="{mid}" chatroom="All Chat Rooms" id="All Chat Rooms" senderCallsign="{naam}">'
         f'<chatgrp uid0="{uid}" uid1="All Chat Rooms" id="All Chat Rooms"/></__chat><link uid="{uid}" type="a-f-G-U-C" relation="p-p"/>'
         f'<remarks source="BAO.F.ATAK.{uid}" to="All Chat Rooms" time="{ts()}">{tekst}</remarks>')
    return event(f"GeoChat.{uid}.All Chat Rooms.{mid}", "b-t-f", 0, 0, d, 3600, "h-g-i-g-o")


def demo(addr, duur):
    blauw = ["viper", "hawk", "raven", "ghost"]
    rood = ["wolf", "cobra", "bear", "fox"]
    extra = {
        "viper": {3: lambda u, n, la, lo: [chat(u, n, "Blauw op positie bij de bunker"),
                                           event("demo-vijand-1", "a-h-G", LAT - 0.0002, LON + 0.0011, '<contact callsign="Sluipschutter"/><remarks>op de toren</remarks>', 3600, "h-g-i-g-o")]},
        "wolf": {5: lambda u, n, la, lo: [chat(u, n, "Rood rukt op naar de SAM-site")]},
        "hawk": {4: lambda u, n, la, lo: [event("demo-doel", "b-m-p-s-m", LAT + 0.0001, LON - 0.0012, '<contact callsign="Doel: raketsilo"/>', 3600, "h-g-i-g-o")]},
        "cobra": {6: lambda u, n, la, lo: [event(f"{u}-9-1-1", "b-a-o-tbl", la, lo, f'<contact callsign="{n}-Alert"/><emergency type="911 Alert">{n}</emergency>', 600, "h-e")]},
    }
    ts_ = []
    for i, n in enumerate(blauw + rood):
        team = "Blue" if n in blauw else "Red"
        rol = "Team Lead" if i % 4 == 0 else ("Medic" if i % 4 == 2 else "Team Member")
        t = threading.Thread(target=speler, args=(addr, n, team, rol, duur, extra.get(n)))
        t.start()
        ts_.append(t)
    for t in ts_:
        t.join()


def pmr(path, secs=8.0, rate=1_024_000, center=445_850_000):
    """Uitzendingen op kanaal 3 (CTCSS 88,5 Hz) en kanaal 7 (CTCSS 123 Hz), cu8."""
    zend = [(3, 0.5, 2.5, 88.5, 700.0), (7, 3.5, 6.0, 123.0, 1100.0)]
    out = bytearray()
    phase = [0.0] * len(zend)
    rnd = random.Random(1)
    for i in range(int(rate * secs)):
        t = i / rate
        re, im = rnd.gauss(0, 0.03), rnd.gauss(0, 0.03)
        for k, (ch, a, b, ct, toon) in enumerate(zend):
            if a <= t < b:
                off = 446_006_250 + (ch - 1) * 12_500 - center
                m = 2000 * math.sin(2 * math.pi * toon * t) * (0.5 + 0.5 * math.sin(2 * math.pi * 3 * t)) + 300 * math.sin(2 * math.pi * ct * t)
                phase[k] += 2 * math.pi * (off + m) / rate
                re += 0.5 * math.cos(phase[k])
                im += 0.5 * math.sin(phase[k])
        out += bytes((max(0, min(255, int(re * 127.5 + 127.5))), max(0, min(255, int(im * 127.5 + 127.5)))))
    open(path, "wb").write(out)


# ---------------- nagebootste Meshtastic-node (protobuf met de hand) ----------------

def _varint(n):
    out = bytearray()
    n &= (1 << 64) - 1
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def pb_v(tag, n):
    return _varint(tag << 3) + _varint(n)


def pb_f32(tag, n):  # fixed32 / sfixed32
    return _varint(tag << 3 | 5) + struct.pack("<i" if n < 0 else "<I", n)


def pb_float(tag, x):
    return _varint(tag << 3 | 5) + struct.pack("<f", x)


def pb_b(tag, b):
    if isinstance(b, str):
        b = b.encode()
    return _varint(tag << 3 | 2) + _varint(len(b)) + b


def mesh_frame(body):
    return bytes([0x94, 0xC3, len(body) >> 8, len(body) & 0xFF]) + body


def mesh_packet(frm, port, payload, snr=7.25):
    data = pb_v(1, port) + pb_b(2, payload)
    p = pb_f32(1, frm) + pb_f32(2, 0xFFFFFFFF) + pb_b(4, data) + pb_float(8, snr) + pb_v(9, 2) + pb_v(15, 3)
    return mesh_frame(pb_b(2, p))


def mesh_node(addr):
    host, port = addr.split(":")
    srv = socket.socket()
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind((host, int(port)))
    srv.listen(1)
    while True:
        c, _ = srv.accept()
        threading.Thread(target=mesh_sessie, args=(c,), daemon=True).start()


def mesh_sessie(c):
    MIJ, TRACKERS, TELEFOON = 0x1A2B0001, [(0xC0FFEE01, "T1000 sniper", "SNP", 0.0003), (0xC0FFEE02, "T1000 medic", "MED", -0.0004)], 0xBEEF0003
    buf = b""
    try:
        while True:
            d = c.recv(1024)
            if not d:
                return
            buf += d
            i = buf.find(b"\x94\xc3")
            if i < 0 or len(buf) < i + 4:
                continue
            n = buf[i + 2] << 8 | buf[i + 3]
            if len(buf) < i + 4 + n:
                continue
            body, buf = buf[i + 4:i + 4 + n], buf[i + 4 + n:]
            if body[:1] == b"\x18":  # want_config_id (veld 3)
                want, j, sh = 0, 1, 0
                while True:
                    b = body[j]; want |= (b & 0x7F) << sh; j += 1; sh += 7
                    if not b & 0x80:
                        break
                break
        now = int(time.time())
        out = mesh_frame(pb_b(3, pb_v(1, MIJ)))
        out += mesh_frame(pb_b(4, pb_v(1, MIJ) + pb_b(2, pb_b(1, f"!{MIJ:08x}") + pb_b(2, "SkirmTAK gateway") + pb_b(3, "PP") + pb_v(5, 9))))
        for num, naam, kort, _ in TRACKERS:
            user = pb_b(1, f"!{num:08x}") + pb_b(2, naam) + pb_b(3, kort) + pb_v(5, 71)
            out += mesh_frame(pb_b(4, pb_v(1, num) + pb_b(2, user) + pb_float(4, 6.0) + pb_f32(5, now)))
        out += mesh_frame(pb_b(4, pb_v(1, TELEFOON) + pb_b(2, pb_b(1, f"!{TELEFOON:08x}") + pb_b(2, "RAK fox") + pb_b(3, "FOX") + pb_v(5, 9)) + pb_f32(5, now)))
        out += mesh_frame(pb_v(7, want))
        c.sendall(out)
        threading.Thread(target=mesh_luister, args=(c,), daemon=True).start()
        stap = 0
        while True:
            for k, (num, naam, kort, dlat) in enumerate(TRACKERS):
                hoek = stap * 0.15 + k * 2
                la, lo = LAT + dlat + 0.00015 * math.sin(hoek), LON + 0.0006 * (k - 0.5) + 0.0002 * math.cos(hoek)
                pos = pb_f32(1, int(la * 1e7)) + pb_f32(2, int(lo * 1e7)) + pb_f32(4, int(time.time()))
                c.sendall(mesh_packet(num, 3, pos, 5.5 - k * 3))
                if stap % 6 == 0:
                    c.sendall(mesh_packet(num, 67, pb_b(2, pb_v(1, 90 - (stap // 6) % 60 - k * 10))))
            hoek = stap * 0.1
            la, lo = LAT - 0.0001 + 0.0002 * math.sin(hoek), LON + 0.0009 + 0.0002 * math.cos(hoek)
            tak = (pb_b(2, pb_b(1, "fox-lora") + pb_b(2, "ANDROID-demo-fox-lora")) + pb_b(3, pb_v(1, 1) + pb_v(2, 5))
                   + pb_b(4, pb_v(1, 64)) + pb_b(5, pb_f32(1, int(la * 1e7)) + pb_f32(2, int(lo * 1e7)) + pb_v(3, 2) + pb_v(4, 1) + pb_v(5, int(math.degrees(hoek) + 90) % 360)))
            c.sendall(mesh_packet(TELEFOON, 72, tak, -2.5))
            if stap % 40 == 10:
                c.sendall(mesh_packet(TRACKERS[0][0], 1, b"Sluipschutter in positie op de dijk"))
            if stap % 40 == 30:
                c.sendall(mesh_packet(TELEFOON, 72, pb_b(2, pb_b(1, "fox-lora") + pb_b(2, "ANDROID-demo-fox-lora")) + pb_b(6, pb_b(1, "Geen 4G hier, via LoRa"))))
            stap += 1
            time.sleep(10)
    except OSError:
        return


def mesh_luister(c):
    """Toont wat de server naar het mesh stuurt (tekst)."""
    try:
        while c.recv(1024):
            pass
    except OSError:
        pass


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "--pmr":
        pmr(sys.argv[2])
    elif len(sys.argv) > 2 and sys.argv[1] == "--mesh":
        mesh_node(sys.argv[2])
    else:
        demo(sys.argv[1] if len(sys.argv) > 1 else "127.0.0.1:8088", int(sys.argv[2]) if len(sys.argv) > 2 else 600)

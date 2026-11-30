#!/usr/bin/env python3
"""
Synthesizes the approved TS_Transfer cast sound effect (04A_dry_blade_drag: swift,
razor-sharp, strictly non-elastic dry metallic/bone blade drag with jagged catches
and subtle un-smooth L->R transfer) and encodes Transfer_cast.ogg directly via
UE 4.26.1's native libvorbis_64.dll + libogg_64.dll.
"""
import ctypes
import math
import os
import random
import struct

WORKSPACE_ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", ".."))
REFERENCES_DIR = (
    os.path.abspath(os.environ["DH_REFERENCES_DIR"])
    if os.environ.get("DH_REFERENCES_DIR")
    else os.path.join(WORKSPACE_ROOT, "references")
)
OGG_DIR = os.path.join(
    REFERENCES_DIR,
    "WindowsServer", "Engine", "Binaries", "ThirdParty", "Ogg", "Win64", "VS2015",
)
VORBIS_DIR = os.path.join(
    REFERENCES_DIR,
    "WindowsServer", "Engine", "Binaries", "ThirdParty", "Vorbis", "Win64", "VS2015",
)
OUT_OGG = os.path.join(os.path.dirname(__file__), "assets", "Transfer_cast.ogg")

SAMPLE_RATE = 44100
CHANNELS = 2
DURATION_SEC = 2.10
TOTAL_FRAMES = int(SAMPLE_RATE * DURATION_SEC)  # 92,610 frames
TWO_PI = 2.0 * math.pi
INV_SR = 1.0 / SAMPLE_RATE


class OggPacket(ctypes.Structure):
    _fields_ = [
        ("packet", ctypes.POINTER(ctypes.c_ubyte)),
        ("bytes", ctypes.c_long),
        ("b_o_s", ctypes.c_long),
        ("e_o_s", ctypes.c_long),
        ("granulepos", ctypes.c_int64),
        ("packetno", ctypes.c_int64),
    ]


class OggPage(ctypes.Structure):
    _fields_ = [
        ("header", ctypes.POINTER(ctypes.c_ubyte)),
        ("header_len", ctypes.c_long),
        ("body", ctypes.POINTER(ctypes.c_ubyte)),
        ("body_len", ctypes.c_long),
    ]


class StaticBiquad:
    """Strictly static 2nd-order filter (coefficients fixed once -> zero elastic pitch bend)."""

    def __init__(self) -> None:
        self.x1 = self.x2 = self.y1 = self.y2 = 0.0
        self.b0 = 1.0
        self.b1 = self.b2 = self.a1 = self.a2 = 0.0

    def set_bp(self, freq: float, q: float) -> "StaticBiquad":
        w0 = TWO_PI * max(35.0, min(SAMPLE_RATE * 0.45, freq)) / SAMPLE_RATE
        cw = math.cos(w0)
        alpha = math.sin(w0) / (2.0 * max(0.3, q))
        a0 = 1.0 + alpha
        self.b0 = alpha / a0
        self.b1 = 0.0
        self.b2 = -alpha / a0
        self.a1 = (-2.0 * cw) / a0
        self.a2 = (1.0 - alpha) / a0
        return self

    def set_hp(self, freq: float, q: float = 0.707) -> "StaticBiquad":
        w0 = TWO_PI * max(40.0, min(SAMPLE_RATE * 0.45, freq)) / SAMPLE_RATE
        cw = math.cos(w0)
        alpha = math.sin(w0) / (2.0 * max(0.3, q))
        a0 = 1.0 + alpha
        self.b0 = ((1.0 + cw) * 0.5) / a0
        self.b1 = (-(1.0 + cw)) / a0
        self.b2 = ((1.0 + cw) * 0.5) / a0
        self.a1 = (-2.0 * cw) / a0
        self.a2 = (1.0 - alpha) / a0
        return self

    def set_lp(self, freq: float, q: float = 0.707) -> "StaticBiquad":
        w0 = TWO_PI * max(40.0, min(SAMPLE_RATE * 0.45, freq)) / SAMPLE_RATE
        cw = math.cos(w0)
        alpha = math.sin(w0) / (2.0 * max(0.3, q))
        a0 = 1.0 + alpha
        self.b0 = ((1.0 - cw) * 0.5) / a0
        self.b1 = (1.0 - cw) / a0
        self.b2 = ((1.0 - cw) * 0.5) / a0
        self.a1 = (-2.0 * cw) / a0
        self.a2 = (1.0 - alpha) / a0
        return self

    def process(self, x: float) -> float:
        y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2
        self.x2, self.x1 = self.x1, x
        self.y2, self.y1 = self.y1, y
        return y


def clamp01(x: float) -> float:
    return 0.0 if x < 0.0 else (1.0 if x > 1.0 else x)


def hard_clip(x: float, lim: float) -> float:
    return lim if x > lim else (-lim if x < -lim else x)


def eval_piecewise(t: float, pts: list[tuple[float, float]]) -> float:
    if t <= pts[0][0]:
        return pts[0][1]
    for k in range(len(pts) - 1):
        t0, v0 = pts[k]
        t1, v1 = pts[k + 1]
        if t <= t1:
            if t1 <= t0:
                return v1
            return v0 + (v1 - v0) * ((t - t0) / (t1 - t0))
    return pts[-1][1]


def synth_dry_blade_drag_stereo() -> tuple[list[float], list[float]]:
    """
    04A_dry_blade_drag (2.10s, 44.1kHz stereo, 92,610 frames):
      - Instant 1.5ms razor-sharp attack
      - Static rigid piercing metallic/bone scrape (2.86 / 4.32 / 6.14 kHz) + coarse body grit
      - Abrupt dry surface catches at 0.28s & 0.70s + subtle stepped L->R transfer
      - Brittle terminal right-side snap at 1.22s + motionless dead-cold crypt air tail
      - ZERO sweeping filters, ZERO comb reverb, ZERO vibrato, ZERO <115Hz spongy bass
    """
    rng = random.Random(701)
    left = [0.0] * TOTAL_FRAMES
    right = [0.0] * TOTAL_FRAMES

    end_scrape_t = 1.22
    scrape_profile = [
        (0.00, 1.05), (0.04, 0.85),
        (0.24, 0.95), (0.28, 0.22), (0.33, 1.05),
        (0.66, 0.80), (0.70, 0.18), (0.76, 1.15),
        (1.18, 1.25), (1.24, 0.30), (1.55, 0.08), (2.10, 0.0),
    ]
    pan_profile = [
        (0.00, 0.05), (0.30, 0.15), (0.35, 0.45),
        (0.72, 0.48), (0.78, 0.82), (1.22, 0.95), (2.10, 0.95),
    ]
    edge_bands = [
        (2860.0, 7.5, 1.15),
        (4320.0, 9.5, 1.55),
        (6140.0, 7.0, 1.10),
    ]
    grit_bands = [
        (760.0, 2.2, 0.85),
        (1540.0, 3.2, 1.10),
    ]

    eb_l = [StaticBiquad().set_bp(f, q) for (f, q, _) in edge_bands]
    eb_r = [StaticBiquad().set_bp(f * (1.031 + 0.008 * idx), q) for idx, (f, q, _) in enumerate(edge_bands)]
    gb_l = [StaticBiquad().set_bp(f, q) for (f, q, _) in grit_bands]
    gb_r = [StaticBiquad().set_bp(f * 1.042, q) for (f, q, _) in grit_bands]

    hp_atk_l = StaticBiquad().set_hp(3900.0, 0.75)
    hp_atk_r = StaticBiquad().set_hp(4250.0, 0.75)
    hp_razor_l = StaticBiquad().set_hp(3900.0, 0.75)
    hp_razor_r = StaticBiquad().set_hp(4250.0, 0.75)

    snap_bp_l = StaticBiquad().set_bp(3450.0, 4.5)
    snap_bp_r = StaticBiquad().set_bp(3720.0, 4.5)

    ch1_l = StaticBiquad().set_bp(1746.0, 15.0)
    ch2_l = StaticBiquad().set_bp(1850.0, 15.0)
    ch1_r = StaticBiquad().set_bp(1762.0, 15.0)
    ch2_r = StaticBiquad().set_bp(1868.0, 15.0)

    out_hp_l = StaticBiquad().set_hp(115.0, 0.707)
    out_hp_r = StaticBiquad().set_hp(115.0, 0.707)
    out_lp_l = StaticBiquad().set_lp(10800.0, 0.707)
    out_lp_r = StaticBiquad().set_lp(10800.0, 0.707)

    hold_cnt_l = hold_cnt_r = 0
    grain_l = grain_r = 0.0
    gate_cnt = tooth_cnt = 0
    gate_val = tooth_amp = 1.0

    for i in range(TOTAL_FRAMES):
        t = i * INV_SR
        env_master = clamp01(t / 0.0015) * clamp01((DURATION_SEC - t) / 0.24)

        nl = rng.uniform(-1.0, 1.0)
        nr = rng.uniform(-1.0, 1.0)
        prof = eval_piecewise(t, scrape_profile)

        hold_cnt_l -= 1
        if hold_cnt_l <= 0:
            hold_cnt_l = rng.randint(7, 26)
            grain_l = rng.uniform(-1.0, 1.0)
        hold_cnt_r -= 1
        if hold_cnt_r <= 0:
            hold_cnt_r = rng.randint(7, 26)
            grain_r = rng.uniform(-1.0, 1.0)

        tooth_cnt -= 1
        if tooth_cnt <= 0:
            tooth_cnt = rng.randint(int(SAMPLE_RATE * 0.0035), int(SAMPLE_RATE * 0.017))
            tooth_amp = rng.uniform(0.14, 0.42) if rng.random() < 0.36 else rng.uniform(0.82, 1.38)

        gate_cnt -= 1
        if gate_cnt <= 0:
            if prof > 0.25 and rng.random() < 0.16:
                gate_cnt = rng.randint(int(SAMPLE_RATE * 0.010), int(SAMPLE_RATE * 0.028))
                gate_val = rng.uniform(0.08, 0.28)
            else:
                gate_cnt = rng.randint(int(SAMPLE_RATE * 0.025), int(SAMPLE_RATE * 0.095))
                gate_val = rng.uniform(0.88, 1.12)

        sp_l = rng.uniform(-1.8, 1.8) if (prof > 0.05 and rng.random() < 0.018 * prof) else 0.0
        sp_r = rng.uniform(-1.8, 1.8) if (prof > 0.05 and rng.random() < 0.018 * prof) else 0.0

        fric_env = prof * tooth_amp * gate_val
        exc_l = hard_clip((grain_l * 0.62 + nl * 0.48 + sp_l * 0.55) * fric_env * 1.45, 0.95)
        exc_r = hard_clip((grain_r * 0.62 + nr * 0.48 + sp_r * 0.55) * fric_env * 1.45, 0.95)

        e_l = e_r = 0.0
        for idx, (_, _, w) in enumerate(edge_bands):
            e_l += eb_l[idx].process(exc_l) * w
            e_r += eb_r[idx].process(exc_r) * w
        edge_l = hard_clip(e_l * 1.15, 0.90) * 0.72
        edge_r = hard_clip(e_r * 1.15, 0.90) * 0.72

        g_l = g_r = 0.0
        for idx, (_, _, w) in enumerate(grit_bands):
            g_l += gb_l[idx].process(exc_l) * w
            g_r += gb_r[idx].process(exc_r) * w
        grit_l = g_l * 0.55
        grit_r = g_r * 0.55

        atk_env = math.exp(-t * 36.0)
        atk_l = hp_atk_l.process(nl * 0.75 + grain_l * 0.55) * atk_env * 1.05
        atk_r = hp_atk_r.process(nr * 0.75 + grain_r * 0.55) * atk_env * 1.05

        razor_l = hp_razor_l.process(exc_l) * 0.24
        razor_r = hp_razor_r.process(exc_r) * 0.24

        snap_l = snap_r = 0.0
        if t >= end_scrape_t:
            dt = t - end_scrape_t
            if dt < 0.22:
                s_env = math.exp(-dt * 28.0)
                s_crk = math.exp(-dt * 95.0)
                snap_l = (snap_bp_l.process(nl + grain_l * 0.7) * s_env + nl * s_crk * 0.55) * 0.95 * 0.52
                snap_r = (snap_bp_r.process(nr + grain_r * 0.7) * s_env + nr * s_crk * 0.55) * 0.95 * 1.15

        chill_env = clamp01(t / 0.06) * math.exp(-max(0.0, t - end_scrape_t) * 2.2)
        ch_l = (ch1_l.process(nl) + ch2_l.process(nl) * 0.92) * chill_env * 0.42
        ch_r = (ch1_r.process(nr) + ch2_r.process(nr) * 0.92) * chill_env * 0.42

        pan = eval_piecewise(t, pan_profile)
        gl = 1.18 - 0.42 * pan
        gr = 0.76 + 0.42 * pan

        mix_l = ((edge_l + grit_l + razor_l + atk_l) * gl + snap_l + ch_l) * env_master
        mix_r = ((edge_r + grit_r + razor_r + atk_r) * gr + snap_r + ch_r) * env_master

        left[i] = hard_clip(out_lp_l.process(out_hp_l.process(mix_l)), 1.0)
        right[i] = hard_clip(out_lp_r.process(out_hp_r.process(mix_r)), 1.0)

    peak = max(max(abs(v) for v in left), max(abs(v) for v in right), 1e-6)
    scale = 0.90 / peak
    left = [v * scale for v in left]
    right = [v * scale for v in right]
    return left, right


def encode_ogg_vorbis(left: list[float], right: list[float], out_path: str) -> bytes:
    os.add_dll_directory(OGG_DIR)
    os.add_dll_directory(VORBIS_DIR)
    ogg = ctypes.CDLL(os.path.join(OGG_DIR, "libogg_64.dll"))
    vorbis = ctypes.CDLL(os.path.join(VORBIS_DIR, "libvorbis_64.dll"))

    vi = ctypes.create_string_buffer(256)
    vc = ctypes.create_string_buffer(256)
    vd = ctypes.create_string_buffer(2048)
    vb = ctypes.create_string_buffer(2048)
    os_state = ctypes.create_string_buffer(2048)

    vorbis.vorbis_info_init(vi)
    vorbis.vorbis_encode_init_vbr.argtypes = [ctypes.c_void_p, ctypes.c_long, ctypes.c_long, ctypes.c_float]
    rc = vorbis.vorbis_encode_init_vbr(vi, CHANNELS, SAMPLE_RATE, ctypes.c_float(0.65))
    assert rc == 0, f"vorbis_encode_init_vbr failed: {rc}"

    vorbis.vorbis_comment_init(vc)
    vorbis.vorbis_analysis_init(vd, vi)
    vorbis.vorbis_block_init(vd, vb)

    ogg.ogg_stream_init(os_state, ctypes.c_int(0x44485434))  # deterministic serial "DHT4"

    hdr = OggPacket()
    hdr_comm = OggPacket()
    hdr_code = OggPacket()
    vorbis.vorbis_analysis_headerout(vd, vc, ctypes.byref(hdr), ctypes.byref(hdr_comm), ctypes.byref(hdr_code))
    ogg.ogg_stream_packetin(os_state, ctypes.byref(hdr))
    ogg.ogg_stream_packetin(os_state, ctypes.byref(hdr_comm))
    ogg.ogg_stream_packetin(os_state, ctypes.byref(hdr_code))

    out = bytearray()
    page = OggPage()
    while ogg.ogg_stream_flush(os_state, ctypes.byref(page)) != 0:
        out.extend(ctypes.string_at(page.header, page.header_len))
        out.extend(ctypes.string_at(page.body, page.body_len))

    vorbis.vorbis_analysis_buffer.restype = ctypes.POINTER(ctypes.POINTER(ctypes.c_float))
    vorbis.vorbis_analysis_buffer.argtypes = [ctypes.c_void_p, ctypes.c_int]

    op = OggPacket()
    chunk = 1024
    pos = 0
    total = len(left)
    eos = False
    while not eos:
        if pos < total:
            n = min(chunk, total - pos)
            buf = vorbis.vorbis_analysis_buffer(vd, n)
            ch0 = buf[0]
            ch1 = buf[1]
            for j in range(n):
                ch0[j] = left[pos + j]
                ch1[j] = right[pos + j]
            vorbis.vorbis_analysis_wrote(vd, n)
            pos += n
        else:
            vorbis.vorbis_analysis_wrote(vd, 0)

        while vorbis.vorbis_analysis_blockout(vd, vb) == 1:
            vorbis.vorbis_analysis(vb, None)
            vorbis.vorbis_bitrate_addblock(vb)
            while vorbis.vorbis_bitrate_flushpacket(vd, ctypes.byref(op)) != 0:
                ogg.ogg_stream_packetin(os_state, ctypes.byref(op))
                while not eos:
                    if ogg.ogg_stream_pageout(os_state, ctypes.byref(page)) == 0:
                        break
                    out.extend(ctypes.string_at(page.header, page.header_len))
                    out.extend(ctypes.string_at(page.body, page.body_len))
                    if ogg.ogg_page_eos(ctypes.byref(page)) != 0:
                        eos = True

    ogg.ogg_stream_clear(os_state)
    vorbis.vorbis_block_clear(vb)
    vorbis.vorbis_dsp_clear(vd)
    vorbis.vorbis_comment_clear(vc)
    vorbis.vorbis_info_clear(vi)

    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    raw = bytes(out)
    with open(out_path, "wb") as f:
        f.write(raw)
    return raw


def verify_decode(ogg_path: str) -> None:
    os.add_dll_directory(OGG_DIR)
    os.add_dll_directory(VORBIS_DIR)
    vf = ctypes.CDLL(os.path.join(VORBIS_DIR, "libvorbisfile_64.dll"))
    ovf = ctypes.create_string_buffer(2048)
    rc = vf.ov_fopen(ogg_path.encode("mbcs"), ovf)
    assert rc == 0, f"ov_fopen verify failed: {rc}"
    vf.ov_time_total.restype = ctypes.c_double
    dur = vf.ov_time_total(ovf, -1)
    buf = ctypes.create_string_buffer(4096)
    bs = ctypes.c_int(0)
    samples = 0
    peak = 0
    sq = 0.0
    while True:
        n = vf.ov_read(ovf, buf, 4096, 0, 2, 1, ctypes.byref(bs))
        if n <= 0:
            break
        cnt = n // 2
        vals = struct.unpack(f"<{cnt}h", buf.raw[:n])
        for v in vals:
            av = abs(v)
            if av > peak:
                peak = av
            sq += v * v
        samples += cnt
    vf.ov_clear(ovf)
    rms = math.sqrt(sq / max(1, samples)) / 32768.0
    print(f"[OK] Verified {ogg_path}: size={os.path.getsize(ogg_path)}B dur={dur:.3f}s frames={samples // CHANNELS} peak={peak/32768.0:.4f} rms={rms:.4f}")
    assert abs(dur - DURATION_SEC) < 0.05
    assert peak / 32768.0 > 0.70 and rms > 0.08


if __name__ == "__main__":
    l, r = synth_dry_blade_drag_stereo()
    encode_ogg_vorbis(l, r, OUT_OGG)
    verify_decode(OUT_OGG)

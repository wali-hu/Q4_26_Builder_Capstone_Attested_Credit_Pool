"""Builds docs/architecture.excalidraw (light mode) and an SVG preview from one list of shapes.
Also checks that no arrow crosses another arrow or passes through a box it does not connect.
Run: python3 docs/architecture.py"""
import json, sys
from pathlib import Path

OUT = Path(__file__).parent
els, boxes, arrows = [], [], []
seed = [1000]

C = {  # stroke, fill
    "actor": ("#1971c2", "#e7f5ff"),
    "program": ("#6741d9", "#f3f0ff"),
    "account": ("#2f9e44", "#ebfbee"),
    "token": ("#e8590c", "#fff4e6"),
    "doc": ("#495057", "#f8f9fa"),
    "status": ("#f08c00", "#fff9db"),
    "repaid": ("#2f9e44", "#ebfbee"),
    "off": ("#e03131", "#fff5f5"),
}
INK, MUTED = "#1e1e1e", "#495057"


def base(kind, x, y, w, h, **kw):
    seed[0] += 1
    e = {
        "id": f"{kind}-{seed[0]}", "type": kind, "x": x, "y": y, "width": w, "height": h, "angle": 0,
        "strokeColor": INK, "backgroundColor": "transparent", "fillStyle": "solid", "strokeWidth": 2,
        "strokeStyle": "solid", "roughness": 0, "opacity": 100, "groupIds": [], "frameId": None,
        "roundness": None, "seed": seed[0], "version": 1, "versionNonce": seed[0] + 5000, "isDeleted": False,
        "boundElements": None, "updated": 1, "link": None, "locked": False,
    }
    e.update(kw)
    els.append(e)
    return e


def text(x, y, s, size=16, color=INK, bold=False):
    lines = s.split("\n")
    w = max(len(l) for l in lines) * size * 0.56
    h = len(lines) * size * 1.25
    base("text", x, y, w, h, strokeColor=color, text=s, originalText=s, fontSize=size, fontFamily=2,
         textAlign="left", verticalAlign="top", containerId=None, lineHeight=1.25, autoResize=True,
         _bold=bold)


def box(name, x, y, w, h, style, title, body="", tsize=17, bsize=14):
    stroke, fill = C[style]
    base("rectangle", x, y, w, h, strokeColor=stroke, backgroundColor=fill, roundness={"type": 3})
    boxes.append((name, x, y, w, h))
    text(x + 14, y + 10, title, tsize, stroke, bold=True)
    if body:
        text(x + 14, y + 12 + tsize * 1.35, body, bsize, MUTED)


def arrow(a, b, x1, y1, x2, y2, label="", lx=None, ly=None, color=MUTED, dashed=False):
    base("arrow", x1, y1, x2 - x1, y2 - y1, strokeColor=color, roundness={"type": 2},
         points=[[0, 0], [x2 - x1, y2 - y1]], lastCommittedPoint=None, startBinding=None, endBinding=None,
         startArrowhead=None, endArrowhead="arrow", strokeStyle="dashed" if dashed else "solid")
    arrows.append((a, b, x1, y1, x2, y2))
    if label:
        text(lx if lx is not None else x1 + 12, ly if ly is not None else y1 - 40, label, 14, color)


# ---------- layout ----------
text(40, 28, "Attested Credit Pool: architecture", 30, INK, bold=True)
text(40, 74, "Solana devnet · Anchor 1.1.2 · program GUJqaYpPjLxVzw28dybQv3cScZUZVmxzqfaCzaA2V2Dm · "
     "every actor signs with its own wallet (./acp, web UI or any client)", 15, MUTED)

# column headers
text(280, 120, "Actors (wallets)", 16, MUTED, bold=True)
text(780, 120, "On-chain program", 16, MUTED, bold=True)
text(1240, 120, "Accounts it creates and checks", 16, MUTED, bold=True)

# actors
AX, AW, AH = 280, 230, 80
actors = [
    ("admin", 160, "Fund admin", "rules at creation, write-offs", "create_pool\nwrite_off_loan"),
    ("attestor", 270, "Attestor", "custodian or licensed valuer", "attest_collateral"),
    ("committee", 380, "Credit committee", "up to 5 members, threshold", "approve_loan"),
    ("borrower", 490, "Borrower (SME)", "asks, draws, repays", "request_loan · draw_loan\nrepay_loan"),
    ("investor", 600, "Investor (LP)", "USDC in, shares out", "deposit · withdraw"),
]
PX, PY, PW, PH = 790, 150, 380, 540
for name, y, title, body, ixs in actors:
    box(name, AX, y, AW, AH, "actor", title, body)
    arrow(name, "program", AX + AW, y + 52, PX, y + 52, ixs, lx=AX + AW + 14, ly=y + 52 - 18 * (ixs.count("\n") + 1) - 6,
          color="#1971c2")

# off-chain documents
box("docs", 40, 262, 180, 96, "doc", "Collateral documents", "off-chain\nsha256 = evidence_hash", 15, 13)
arrow("docs", "attestor", 220, 322, AX, 322, "checks", lx=226, ly=298)

# program
box("program", PX, PY, PW, PH, "program", "attested_credit_pool", (
    "9 instructions\n\n"
    "Pool setup: create_pool\n"
    "Money in / out: deposit, withdraw\n"
    "Loan lifecycle: request_loan, attest_collateral,\n"
    "  approve_loan (x threshold), draw_loan,\n"
    "  repay_loan or write_off_loan (after due)\n\n"
    "draw_loan pays only if:\n"
    "  attested and approvals >= threshold\n"
    "  amount <= collateral x max LTV\n"
    "  attestation not older than max age\n"
    "  recorded idle USDC >= amount\n\n"
    "V = idle + outstanding (not vault balance)\n"
    "share price = V / S"), 20, 14)

# accounts
QX, QW, QH = 1250, 400, 78
accounts = [
    ("pool", 150, "Pool  ·  PDA [\"pool\", admin, pool_id]", "settings, committee, idle, outstanding"),
    ("sharemint", 243, "Share mint  ·  PDA [\"shares\", pool]", "mint authority = pool PDA"),
    ("vault", 336, "Vault  ·  ATA(pool, USDC)", "only the pool PDA can sign USDC out"),
    ("loan", 429, "Loan  ·  PDA [\"loan\", pool, borrower, nonce]", "amount, hash, value, approvals, status"),
    ("evidence", 522, "EvidenceRecord  ·  PDA [\"evidence\", pool, hash]", "a document hash is used once per pool"),
    ("shares", 615, "Investor shares  ·  ATA(investor, share mint)", "created on the first deposit"),
]
for name, y, title, body in accounts:
    box(name, QX, y, QW, QH, "account", title, body, 15, 13)
    arrow("program", name, PX + PW, y + QH / 2, QX, y + QH / 2, color="#2f9e44")

# CPI
box("token", PX, 760, PW, 96, "token", "SPL Token program (CPI)",
    "transfer_checked · mint_to · burn\nAssociated Token + System: create accounts", 17, 14)
arrow("program", "token", PX + PW / 2, PY + PH, PX + PW / 2, 760, "CPI, pool PDA signs\nwith its seeds",
      lx=PX + PW / 2 + 12, ly=PY + PH + 10, color="#e8590c")

# loan status chain
text(40, 900, "Loan status (each action has exactly one allowed \"from\" status)", 16, MUTED, bold=True)
SY, SW, SH = 940, 170, 60
st = [("req", 40, "Requested", "status"), ("att", 330, "Attested", "status"), ("drawn", 620, "Drawn", "status"),
      ("repaid", 910, "Repaid", "repaid")]
for name, x, title, style in st:
    box(name, x, SY, SW, SH, style, title, "", 17)
box("off", 620, 1060, SW, SH, "off", "WrittenOff", "", 17)
arrow("req", "att", 210, SY + 30, 330, SY + 30, "attest", lx=226, ly=SY + 6, color="#f08c00")
arrow("att", "drawn", 500, SY + 30, 620, SY + 30, "approve, draw", lx=510, ly=SY + 6, color="#f08c00")
arrow("drawn", "repaid", 790, SY + 30, 910, SY + 30, "repay", lx=806, ly=SY + 6, color="#2f9e44")
arrow("drawn", "off", 705, SY + SH, 705, 1060, "write-off after due_at", lx=717, ly=SY + SH + 18, color="#e03131")
text(1120, 944, "Draw: V unchanged (idle -> outstanding)\nRepay: V + fee, share price up\n"
     "Write-off: V - principal, share price down,\nno USDC moves", 14, MUTED)


# ---------- checks: arrows never cross, never run through a box they do not connect ----------
def seg_cross(a, b):
    (x1, y1, x2, y2), (x3, y3, x4, y4) = a, b
    def o(ax, ay, bx, by, cx, cy):
        v = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
        return 0 if abs(v) < 1e-9 else (1 if v > 0 else -1)
    return (o(x1, y1, x2, y2, x3, y3) * o(x1, y1, x2, y2, x4, y4) < 0 and
            o(x3, y3, x4, y4, x1, y1) * o(x3, y3, x4, y4, x2, y2) < 0)


def seg_in_box(s, b, pad=2):
    x1, y1, x2, y2 = s
    _, bx, by, bw, bh = b
    for t in [i / 50 for i in range(1, 50)]:
        x, y = x1 + (x2 - x1) * t, y1 + (y2 - y1) * t
        if bx + pad < x < bx + bw - pad and by + pad < y < by + bh - pad:
            return True
    return False


problems = []
for i, a in enumerate(arrows):
    for b in arrows[i + 1:]:
        if seg_cross(a[2:], b[2:]):
            problems.append(f"arrow {a[0]}->{a[1]} crosses {b[0]}->{b[1]}")
    for bx in boxes:
        if bx[0] not in (a[0], a[1]) and seg_in_box(a[2:], bx):
            problems.append(f"arrow {a[0]}->{a[1]} runs through box {bx[0]}")
for i, a in enumerate(boxes):
    for b in boxes[i + 1:]:
        if a[1] < b[1] + b[3] and b[1] < a[1] + a[3] and a[2] < b[2] + b[4] and b[2] < a[2] + a[4]:
            problems.append(f"boxes {a[0]} and {b[0]} overlap")
if problems:
    print("\n".join(problems))
    sys.exit(1)

# ---------- write excalidraw ----------
clean = [{k: v for k, v in e.items() if not k.startswith("_")} for e in els]
doc = {"type": "excalidraw", "version": 2, "source": "https://excalidraw.com", "elements": clean,
       "appState": {"viewBackgroundColor": "#ffffff", "gridSize": None, "theme": "light"}, "files": {}}
(OUT / "architecture.excalidraw").write_text(json.dumps(doc, indent=1))

# ---------- SVG preview (for checking the layout; Excalidraw is the source) ----------
W = max(e["x"] + e["width"] for e in els) + 40
H = max(e["y"] + e["height"] for e in els) + 40
svg = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W:.0f}" height="{H:.0f}" '
       f'style="background:#fff;font-family:Helvetica,Arial,sans-serif">',
       '<defs><marker id="h" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" '
       'orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" fill="context-stroke"/></marker></defs>']
esc = lambda s: s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
for e in els:
    if e["type"] == "rectangle":
        svg.append(f'<rect x="{e["x"]}" y="{e["y"]}" width="{e["width"]}" height="{e["height"]}" rx="10" '
                   f'fill="{e["backgroundColor"]}" stroke="{e["strokeColor"]}" stroke-width="2"/>')
    elif e["type"] == "arrow":
        dash = ' stroke-dasharray="6 5"' if e["strokeStyle"] == "dashed" else ""
        svg.append(f'<line x1="{e["x"]}" y1="{e["y"]}" x2="{e["x"] + e["width"]}" y2="{e["y"] + e["height"]}" '
                   f'stroke="{e["strokeColor"]}" stroke-width="2" marker-end="url(#h)"{dash}/>')
    elif e["type"] == "text":
        w = "bold" if e.get("_bold") else "normal"
        for i, line in enumerate(e["text"].split("\n")):
            svg.append(f'<text x="{e["x"]}" y="{e["y"] + e["fontSize"] * (1.0 + 1.25 * i)}" '
                       f'font-size="{e["fontSize"]}" font-weight="{w}" fill="{e["strokeColor"]}" '
                       f'xml:space="preserve">{esc(line)}</text>')
svg.append("</svg>")
(OUT / "architecture.svg").write_text("\n".join(svg))
print(f"ok: {len(els)} elements, {len(arrows)} arrows, {len(boxes)} boxes, no crossings; {W:.0f} x {H:.0f}")

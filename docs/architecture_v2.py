"""v2 (private pool). Builds docs/architecture-v2.excalidraw (light mode) and an SVG preview from one list of
shapes, with the same helpers and checks as docs/architecture.py (v1): no arrow crosses another arrow or passes
through a box it does not connect, no boxes overlap.
Run: python3 docs/architecture_v2.py"""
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
    "runtime": ("#0c8599", "#e3fafc"),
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
text(40, 28, "Private Credit Pool (v2): architecture", 30, INK, bold=True)
text(40, 74, "Solana devnet · Anchor 1.1.2 · program EXB4gXKedBYu7UKvYvifdq4K9fARbeZyALroQUdUftjJ · "
     "solid = on-chain transaction, dashed = off-chain message", 15, MUTED)

text(280, 120, "Actors", 16, MUTED, bold=True)
text(800, 120, "On-chain program", 16, MUTED, bold=True)
text(1310, 120, "Accounts (PDAs) it creates and checks", 16, MUTED, bold=True)

# actors: who signs what (borrower and attestor never sign a draw transaction)
AX, AW, AH = 280, 270, 84
PX, PY, PW, PH = 800, 150, 440, 690
on_chain = [
    ("admin", 160, "Fund admin", "wallet", "create_pool · set_kyc_root\nset_attestor · grant_auditor"),
    ("investor", 280, "Investor (browser)", "wallet + note secrets", "deposit"),
    ("relayer", 400, "Fund relayer", "wallet, signs for others", "draw_loan · post_loan_note\nwithdraw (fee)"),
    ("borrower", 520, "Borrower SME (browser)", "KYC secret k, no wallet", "repay_loan from the\nfresh payout address"),
]
for name, y, title, body, ixs in on_chain:
    box(name, AX, y, AW, AH, "actor", title, body)
    arrow(name, "program", AX + AW, y + 56, PX, y + 56, ixs, lx=AX + AW + 14,
          ly=y + 56 - 18 * (ixs.count("\n") + 1) - 6, color="#1971c2")
box("attestor", AX, 640, AW, AH, "actor", "Attestor (custodian)", "Ed25519 key, no transaction")
box("auditor", AX, 760, AW, AH, "actor", "Auditor", "wallet + x25519 key")
arrow("auditor", "program", AX + AW, 760 + 56, PX, 760 + 56, "record_audit", lx=AX + AW + 14, ly=760 + 56 - 24,
      color="#1971c2")

# off-chain messages, all inside the actor column (dashed)
arrow("investor", "relayer", AX + 40, 280 + AH, AX + 40, 400, "withdraw proof,\nfresh recipient",
      lx=60, ly=280 + AH + 2, color="#1971c2", dashed=True)
arrow("borrower", "relayer", AX + 40, 520, AX + 40, 400 + AH, "draw proof +\nsigned attestation",
      lx=60, ly=400 + AH + 2, color="#1971c2", dashed=True)
arrow("attestor", "borrower", AX + 40, 640, AX + 40, 520 + AH, "signs H(collateral,\nborrowerId, salt)",
      lx=60, ly=520 + AH + 2, color="#1971c2", dashed=True)
box("kyc", 40, 160, 200, 84, "doc", "KYC list (off-chain)", "admin's Poseidon tree\nof H(k); root on-chain", 15, 13)
arrow("kyc", "admin", 240, 202, AX, 202, "", color=MUTED, dashed=True)

# program
box("program", PX, PY, PW, PH, "program", "private_credit_pool", (
    "11 instructions\n\n"
    "Setup: create_pool, set_kyc_root, set_attestor\n"
    "Money in: deposit (shares and note commitment\n"
    "  computed on-chain, leaf added to the tree)\n"
    "Loans: draw_loan, post_loan_note,\n"
    "  repay_loan, write_off_loan (after due date)\n"
    "Audit: grant_auditor, record_audit\n"
    "Money out: withdraw (nullifier + change note)\n\n"
    "draw_loan pays only if:\n"
    "  previous ix is Ed25519, fixed layout,\n"
    "    signer = pool attestor, message names this\n"
    "    pool + commitment, not too old, unused\n"
    "  Groth16: borrower is in the KYC tree and\n"
    "    amount x 10000 <= collateral x max LTV\n"
    "  proof bound to pool + payout account (ctxHash)\n\n"
    "withdraw pays only if:\n"
    "  root is one of the last 30, nullifier unused\n"
    "  Groth16: owns a note with >= w shares\n"
    "  payout = w x V / S, relayer fee <= payout\n\n"
    "V = idle + outstanding, share value = V / S"), 20, 14)

# accounts
QX, QW, QH = 1320, 490, 70
accounts = [
    ("pool", 150, "PrivatePool  ·  [\"ppool\", admin, pool_id]", "totals, KYC root, attestor, viewing key"),
    ("tree", 236, "NoteTree  ·  [\"tree\", pool]", "depth 20, last 30 roots"),
    ("vault", 322, "Vault  ·  ATA(pool, USDC)", "only the pool PDA signs USDC out"),
    ("loan", 408, "LoanRecord  ·  [\"loan\", pool, loan_commitment]", "principal, due date, status, note posted"),
    ("att", 494, "AttestationRecord  ·  [\"att\", pool, att_commitment]", "each attestation is used once"),
    ("nul", 580, "NullifierRecord  ·  [\"nullifier\", pool, H(n)]", "each note is spent once"),
    ("grant", 666, "AuditorGrant  ·  [\"grant\", pool, auditor]", "viewing key encrypted to the auditor"),
    ("audit", 752, "AuditRecord  ·  [\"audit\", pool, n]", "report hash + snapshot of the totals"),
]
for name, y, title, body in accounts:
    box(name, QX, y, QW, QH, "account", title, body, 15, 13)
    arrow("program", name, PX + PW, y + QH / 2, QX, y + QH / 2, color="#2f9e44")

# runtime pieces the program uses
RY, RH = 920, 96
box("ed", 560, RY, 300, RH, "runtime", "Ed25519 precompile", "read via the instructions\nsysvar (same transaction)", 16, 13)
box("bn", 880, RY, 300, RH, "runtime", "alt_bn128 + Poseidon syscalls", "Groth16 pairing check,\nnote tree hashes", 16, 13)
box("token", 1200, RY, 300, RH, "token", "SPL Token program (CPI)", "transfer_checked;\npool PDA signs with its seeds", 16, 13)
arrow("program", "ed", 830, PY + PH, 760, RY, color="#0c8599")
arrow("program", "bn", 1020, PY + PH, 1020, RY, color="#0c8599")
arrow("program", "token", 1210, PY + PH, 1300, RY, color="#e8590c")

# what an observer sees
text(40, 900, "What anyone can see", 16, MUTED, bold=True)
text(40, 928, "deposits (wallet, amount) · pool totals\nloan amount + due date · repaid or not\n"
     "withdraw shares + payout · relayer signs", 13, MUTED)
text(40, 1000, "What stays private", 16, MUTED, bold=True)
text(40, 1028, "which business borrowed · collateral, LTV, rate\nwhich deposit a withdraw spends\n"
     "(auditor with the viewing key sees all)", 13, MUTED)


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
(OUT / "architecture-v2.excalidraw").write_text(json.dumps(doc, indent=1))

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
(OUT / "architecture-v2.svg").write_text("\n".join(svg))
print(f"ok: {len(els)} elements, {len(arrows)} arrows, {len(boxes)} boxes, no crossings; {W:.0f} x {H:.0f}")

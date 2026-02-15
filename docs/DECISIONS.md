## D1 — NRF‑1.1 como byte‑canon
## D2 — CIDv1 raw/sha2‑256
## D3 — URL por CID e did:cid:<cid>
## D4 — Receipts JWS; PQ híbrido futuro
## D5 — Ledger por prefixo
## D6 — Gate REST minimalista
## D7 — Sub‑receipts desativados no MVP
## D8 — Binding determinístico (name‑match > fallback 1↔1 > erro)

---

## D9 — Universal Registry: Everything is a Chip

### The foundation: byte-level canon

Everything in UBL depends on **NRF-1.1** — deterministic byte-level
canonicalization. Sorted keys, NFC normalization, stripped nulls/BOM.

Same data → same bytes → same CID. Always. On any machine, in any language.

This is what permits the entire chip model:

- **CID = identity** — because bytes are deterministic, the hash is stable.
  The CID isn't a pointer to data; it *is* the data's fingerprint.
- **Composable transistors** — policies evaluate the canonical form (rho),
  not some arbitrary serialization. Every gate sees the same signal.
- **Verifiable receipts** — body_cid is BLAKE3 over canonical bytes.
  Anyone can recompute. Tamper = different CID = caught.
- **Content-addressed graph** — parent CIDs chain chips together.
  The graph is self-verifying because every node is its own proof.

`rho.normalize` is the first step in every circuit. Before any transistor
fires, the signal must be in canonical byte form. The wire must be clean.
Without the canon, there are no chips — just data.

### What UBL is

UBL is a **Universal Registry**. Everything that enters it is a **chip** — a
content-addressed, signed, typed piece of data identified by its CID.

A chip is not a metaphor. It is **hardware on a text file**. A logic unit.

- An app is a chip.
- A tenant is a chip.
- A user is a chip.
- A policy is a chip.
- A token is a chip.
- An invoice, a verification, an invite — all chips.

### The circuit

```
Signal in (chip body)
    │
    ▼
┌──────────────────┐
│  rho.normalize   │  canonical form (NRF). The wire.
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│  policy gate(s)  │  semantic transistors. ALLOW or DENY.
│                  │  loaded from the chip graph:
│                  │    ubl root policy
│                  │    → app policies
│                  │    → tenant policies
│                  │    → chip-specific policies
└────────┬─────────┘
         │ ALLOW
         ▼
┌──────────────────┐
│  certified       │  deterministic runtime.
│  runtime         │  produces receipt chain:
│                  │    WA → Transition → WF
└────────┬─────────┘
         │
         ▼
    Receipt (CID = identity, proof = JWS)
```

### Semantic transistors

**rho** is the signal in canonical form. The policy gate is a **transistor** —
it lets the signal through or blocks it. Auth is a transistor. RBAC is a
transistor. Rate limiting is a transistor. CORS is a transistor. They compose
in series: the chip passes through all of them.

An app chip defines which transistors are in its circuit. A tenant chip can
add more. The chip that wants to run passes through all gates in order.

### Policy loading

When a chip wants to enter the registry or execute:

1. **Gate** receives the request.
2. Gate loads the **UBL root policy** — the genesis chip, self-signed,
   defines universal rules (what types are allowed, max sizes, etc.).
3. Gate resolves the **chip's ancestry** by walking parent CIDs
   (chip → tenant → app → root).
4. Gate loads **policies attached to each level** of the chain:
   - `ubl/policy.auth` — who can submit chips here?
   - `ubl/policy.rbac` — what roles/permissions apply?
   - `ubl/policy.ratelimit` — how fast?
   - `ubl/policy.cors` — which origins?
   - `ubl/policy.schema` — what shape must the body have?
5. Each policy is a **gate (transistor)**. Signal passes through each.
   Any DENY stops the circuit.
6. If all gates pass → chip enters the **certified runtime**.
7. Runtime produces WA → Transition → WF receipt chain.
8. The receipt CID is the chip's identity. The proof is the JWS.

### Bootstrap

The **genesis chip** is the UBL root policy. It is self-signed and baked
into the gate binary as a constant. It defines:

- Valid chip types
- The bootstrap auth policy (dev token for first run)
- Default rate limits and size limits

Everything after genesis is a chip created through the pipeline.
The first app chip is created by the genesis policy. The first tenant chip
is created under that app. The first user chip is created under that tenant.
Each creation goes through the full circuit.

### What the gate is NOT

The gate is **not** a traditional API server with middleware. It is a
**chip processor**. The HTTP layer is just the transport. The real work is:

1. Deserialize → rho.normalize (NRF canonical form)
2. Load policy circuit from chip graph
3. Evaluate transistors in order
4. If ALLOW → certified runtime → receipt chain
5. Return CID

### Implications

- No hardcoded auth middleware — auth is a policy chip
- No hardcoded RBAC — RBAC is a policy chip
- No hardcoded rate limits — rate limiting is a policy chip
- The current middleware (auth, ratelimit, CORS) becomes a **fast path**
  that reads its config from policy chips in the store, not from env vars
- Every state change produces a receipt. No exceptions.
- The CLI (`ublx`) is just a chip submitter. `ublx user create` submits
  a `ubl/user` chip through the full pipeline.

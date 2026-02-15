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

---

## D10 — RB = Reasoning Bit

### The name

**RB** stands for **Reasoning Bit**. Not "Ruby Bytecode", not "Register-Based".

**RB-VM** = Reasoning Bit Virtual Machine.

### The atom

In hardware, the atom is the transistor: a gate that computes 0 or 1
based on voltage. It doesn't know what it's computing.

In UBL, the atom is the **Reasoning Bit**: a gate that computes
ALLOW, DENY, or REQUIRE based on context. It knows exactly what it is
deciding, why, under what policy, with what evidence.

```text
Transistor:     Voltage(in)  → {0, 1}
Reasoning Bit:  Context(in)  → {ALLOW, DENY, REQUIRE}
```

The crucial difference: the Reasoning Bit carries its own meaning.
A transistor does not "know" that it is computing a KYC check.
A Reasoning Bit knows exactly what it is deciding.

### The three decisions

- **ALLOW** — signal passes through. Proceed.
- **DENY** — signal blocked. Becomes a Ghost (receipt persists as evidence).
- **REQUIRE** — signal paused. Needs human consent before proceeding.

### The stack

| Component | What it is |
|---|---|
| RB-VM | The machine that executes reasoning bits |
| RB bytecode | Compiled reasoning bits — the "chip" in hardware terms |
| Fuel metering | Power budget — how much reasoning this bit is allowed to do |
| Transition receipt | Proof that reasoning happened (layer -1 → layer 0) |
| Composition | How reasoning bits combine: Sequential, Parallel, All, Any, Majority, KofN |

### What this means for the codebase

The current `Policy { allow: bool }` in `engine.rs` is a **dead reasoning
bit** — it doesn't reason, it just holds a static value.

The real policy model:

1. Load reasoning bits from the chip graph (ancestry walk)
2. Execute them in the RB-VM (deterministic, fuel-metered)
3. Collect their decisions (ALLOW/DENY/REQUIRE)
4. Compose them (Sequential + All/Any/Majority/KofN)
5. Final decision → receipt

Auth is a reasoning bit. RBAC is a reasoning bit. Rate limiting is a
reasoning bit. CORS is a reasoning bit. They compose into the circuit
that every chip passes through.

### Lineage

This is the second work. The first work (LogLine Papers, DOI:
10.5281/zenodo.18644847) defined the PolicyBit — the semantic transistor.
UBL's Reasoning Bit is the same concept, evolved:

- **Byte-level canon** (NRF) instead of JSON-only (JSON✯Atomic)
- **DAG parents** instead of linear `prev_cid` chain
- **RB-VM** with real bytecode and fuel metering (LogLine had no VM)
- **Transition receipts** proving the layer jump (novel)
- **Content-addressed everything** — the CID is the identity, not a field

---

## D11 — Fractal Layers: RB → Chip → Policy Bit

### The insight

The architecture is fractal. The same pattern repeats at every scale:

```text
Layer 0:  Reasoning Bits (RB)     — atomic decisions: ALLOW/DENY/REQUIRE
Layer 1:  Chips                    — graphs of RBs wired into a circuit
Layer 2:  Policy Bits              — compositions of Chips into governance
Layer 3:  ...                      — Policy Bits compose further
```

A Reasoning Bit is a **transistor**.
A Chip is an **integrated circuit** made of transistors.
A Policy Bit is a **board** made of chips.
Boards compose into **systems**.

Same pattern, every level. **Fractal byte.** That's the name.

### Layer 0 — Reasoning Bit (RB)

The atom. A single decision gate.

- Takes context in
- Evaluates a condition
- Returns ALLOW, DENY, or REQUIRE
- Has a fallback decision (fail-closed by default)
- Declares what context it needs (`requires_context`)
- Executed in the RB-VM (deterministic, fuel-metered)
- Produces a transition receipt as proof

An RB is content-addressed. Its CID is its identity.

### Layer 1 — Chip

A graph of Reasoning Bits wired together.

- Defines which RBs are in the circuit and how they connect
- Has inputs (what the chip needs) and outputs (what it produces)
- Has a HAL (Hardware Abstraction Layer) — what the chip can and cannot do
- Evaluated by running all RBs and composing their decisions
- The composition defines the wiring: Sequential or Parallel,
  with aggregation: All, Any, Majority, KofN

A Chip is content-addressed. Its CID is its identity.
A Chip is itself a receipt — it went through the pipeline to be created.

### Layer 2 — Policy Bit

A composition of Chips into governance.

- An app defines its Policy Bit: which Chips form its governance circuit
- A tenant can extend the Policy Bit with additional Chips
- The gate loads the Policy Bit for a given scope and evaluates it
- The Policy Bit is the full circuit that every incoming chip must pass through

A Policy Bit is content-addressed. Its CID is its identity.

### The fractal property

At every layer, the unit:

1. Is content-addressed (CID = identity)
2. Is signed (JWS proof)
3. Has parents (chained in the DAG)
4. Went through the pipeline to be created (receipt)
5. Can be composed into the next layer up

A Policy Bit can itself be a component of a higher-level Policy Bit.
There is no ceiling. The pattern repeats.

### How the gate uses this

When a chip wants to enter the registry:

1. Gate resolves the chip's ancestry (parents → tenant → app → root)
2. At each level, gate collects the **Policy Bit** attached to that level
3. Each Policy Bit expands into its **Chips**
4. Each Chip expands into its **Reasoning Bits**
5. RBs execute in the RB-VM (bottom-up)
6. Decisions compose upward: RB → Chip → Policy Bit → final decision
7. If ALLOW → certified runtime → receipt chain
8. If DENY → Ghost receipt (evidence preserved)
9. If REQUIRE → paused, awaiting human consent

### Example: auth as a fractal circuit

```text
Policy Bit: "app-governance"
  ├── Chip: "auth-circuit"
  │     ├── RB: "bearer-token-valid"     → ALLOW/DENY
  │     ├── RB: "token-not-revoked"      → ALLOW/DENY
  │     └── RB: "kid-scope-check"        → ALLOW/DENY
  │     (composition: Sequential + All)
  ├── Chip: "rate-limit-circuit"
  │     └── RB: "token-bucket-check"     → ALLOW/DENY
  │     (composition: Sequential + All)
  └── Chip: "cors-circuit"
        └── RB: "origin-allowed"         → ALLOW/DENY
        (composition: Sequential + All)
  (composition: Sequential + All)
```

Every RB produces a receipt. Every Chip produces a composed receipt.
The Policy Bit produces the final governance receipt. All content-addressed.
All verifiable. All fractal.

---

## D12 — One Entrance, Receipt as Ticket

### The door

There is exactly one entrance: the input before the RB-VM.

CLI, API wrappers, MCP servers, SDKs — these are all **roads to the door**.
They exist to make sure chips arrive. But they are not the door.
The door is the gate. The gate has one opening.

A chip knocks. It must say what it wants to do.

### The protocol

```text
1. KNOCK     — chip arrives at the gate with its intent declared
2. CHECK     — gate loads the fractal circuit for this chip's ancestry
               and evaluates: is this intent possible? sufficient?
3. REGISTER  — WA receipt: "we are about to do this" (before)
4. EXECUTE   — certified runtime processes the chip
5. REGISTER  — WF receipt: "this is what happened" (after)
6. DONE      — chip is in the registry, receipt chain is the proof
```

The receipt is not a log. The receipt is the **ticket**.
At every step of the pipeline, the chip must present its receipt
from the previous step to proceed. No receipt → no next step.

```text
KNOCK → [receipt₀] → CHECK → [receipt₁] → REGISTER(WA) → [receipt₂]
  → EXECUTE → [receipt₃] → REGISTER(WF) → [receipt₄] → DONE
```

Each receipt is appended. Each receipt is required. The chain is the
proof that the chip passed through every stage of the pipeline.

### The ghost — open question

What exactly is a ghost? We don't have the full answer yet.

What we know:

- Every stage of the pipeline produces a receipt, regardless of outcome.
- A DENY at any stage is recorded — evidence is always preserved.
- A chip that makes it all the way through is registered (success).

Possible interpretations (not yet settled):

```text
Interpretation A — ghost = any DENY
  KNOCK → CHECK(DENY) → ghost receipt → end
  KNOCK → CHECK(ALLOW) → WA → EXECUTE(fail) → ghost receipt → end

Interpretation B — ghost = allowed in but didn't make it through
  KNOCK → CHECK(DENY) → rejection receipt → end (not a ghost)
  KNOCK → CHECK(ALLOW) → WA → EXECUTE(fail) → ghost receipt → end

Interpretation C — ghost = something else entirely
  (to be discovered)
```

What we **do** know: the receipt chain captures everything regardless.
The `ghost` flag is metadata on the receipt — its precise semantics
can be refined as we build. The architecture doesn't depend on settling
this now. Every stage receipts. Every receipt is evidence.

### What this means for the codebase

- **One endpoint**: `POST /v1/chips` is the door. Everything enters here.
- **Intent declaration**: the chip body must declare `@type` and what
  it wants to do. No ambiguous requests.
- **Receipt chain**: every stage appends a receipt. The chain is
  required to proceed. Not optional metadata — structural requirement.
- **CLI/SDK/MCP**: all roads lead to `POST /v1/chips`. They format
  the chip, they help the user declare intent, but they all submit
  to the same door.
- **Ghost mode**: already implemented in the receipt pipeline
  (`ghost: true`). Precise semantics TBD (see open question above).

---

## D13 — The LLM Engine: Accountable Advisor

### The problem

LLMs are powerful but anxious. Ask an LLM to make a binding decision
and it hedges, hallucinates, contradicts itself. It's afraid of being
wrong because it *can* be wrong. That's not where it thrives.

### The insight

Put the LLM exactly where it shines at its most powerful potential:

- **Judging** — "Does this chip body match what the user intended?"
- **Sorting** — "Which chips are most relevant to this query?"
- **Suggesting** — "Based on this policy history, here's the RB you want"
- **Routing** — "This chip belongs in tenant X, not tenant Y"
- **Narrating** — "Here's what happened in this receipt chain, in English"

The LLM advises. The pipeline decides. But the LLM **signs what it did**.

### The correction

The LLM is not a ghost observer. It acts in the world. It judges,
sorts, routes. Those are actions. Actions produce receipts. Receipts
are signed. If the LLM judged wrong — who did this? That LLM.
Write it down, move on.

The LLM:
- **CANNOT** override an RB decision
- **CANNOT** bypass the pipeline
- **MUST** sign every advisory it produces
- **MUST** be identifiable (who judged? which model? which version?)
- **MUST** have its work receipted like any other actor

### The boundary

```text
┌─────────────────────────────────────────────────────┐
│                 DETERMINISTIC PIPELINE               │
│                                                     │
│  KNOCK → CHECK → WA → EXECUTE → WF → DONE          │
│    ▲        ▲              ▲         ▲              │
│    │        │              │         │              │
│  ┌─┴────────┴──────────────┴─────────┴──┐           │
│  │       LLM ENGINE (accountable)       │           │
│  │  judge · sort · suggest · route ·    │           │
│  │  narrate · explain · validate        │           │
│  │                                      │           │
│  │  every action → signed receipt       │           │
│  └──────────────────────────────────────┘           │
│                                                     │
│  The LLM advises. The pipeline decides.             │
│  But the LLM signs what it did.                     │
└─────────────────────────────────────────────────────┘
```

### Rights and duties

The LLM is an actor in the system. Like any actor, it has rights
and duties:

**Rights:**
- Read chips, receipts, policy bits, context
- Suggest decisions, rank options, explain outcomes
- Validate intent ("did you mean to do this?")
- Narrate audit trails in natural language

**Duties:**
- Sign every advisory (who judged, what was the input, what was the output)
- Be identifiable (model, version, configuration — all in the receipt)
- Accept accountability (judged wrong? it's in the receipt chain)
- Operate within its policy scope (an LLM's permissions are RB-governed)

### Where it lives

The LLM Engine is not a layer in the fractal stack. It's a **parallel
channel** — it acts alongside the pipeline and signs its work.

```text
Layer 0:  Reasoning Bits     — decide (deterministic)
Layer 1:  Chips              — compose decisions
Layer 2:  Policy Bits        — govern
          ─────────────────────────────────
Parallel: LLM Engine         — advise (probabilistic, signed)
```

The deterministic layers produce pipeline receipts. The LLM Engine
produces **advisory receipts** — signed, traceable, accountable.

### Why this matters

An LLM that advises is an LLM that thrives. It's not afraid because
the pipeline catches structural errors. But it's accountable because
it signs its work. It can be bold in its suggestions because the
consequences are bounded — the pipeline decides, not the LLM.

Judged wrong? OK. Who did this? That LLM. Write it down, move on.
No drama. No blame game. Just evidence.

---

## D14 — AI Passport: The First App

### What it is

The first application built on UBL is **AI Passport**: an LLM's
identity, rights, and duties as a chip in the registry.

An AI Passport is a chip of type `ubl/ai.passport`. It declares:

- **Who** — which model, which version, which provider
- **Rights** — what this LLM is allowed to do (judge, sort, route, narrate)
- **Duties** — what this LLM must do (sign advisories, be identifiable)
- **Scope** — which apps/tenants this LLM can operate within
- **Limits** — fuel budget, rate limits, context window constraints

### Why it's first

Because if an LLM is going to act in this world — judge, sort,
suggest, route — it needs an identity. Not a username. Not an API key.
A **chip**. Content-addressed, signed, receipted, governed by the
same fractal circuit as everything else.

The AI Passport is the LLM's entry into the registry. Without it,
the LLM cannot produce signed advisories. With it, every advisory
the LLM produces is traceable back to a specific model, version,
and configuration — all verifiable.

### The chip

```text
ubl/ai.passport
├── model: "gpt-4o" | "claude-3.5-sonnet" | ...
├── version: "2025-02-15"
├── provider: "openai" | "anthropic" | ...
├── rights: ["judge", "sort", "route", "narrate"]
├── duties: ["sign_advisory", "identify_self"]
├── scope: { app: "my-app", tenant: "my-tenant" }
├── limits: { fuel: 10000, rpm: 60 }
├── signing_key: "did:ai:..." (the LLM's key)
└── parent: <tenant-chip-cid>
```

The passport is itself a chip. It went through the pipeline.
It was checked by the fractal circuit. It has a receipt.

### Advisory receipts

When an LLM with a passport acts, it produces an advisory receipt:

```text
ubl/advisory
├── passport_cid: <the LLM's passport>
├── action: "judge" | "sort" | "route" | "narrate"
├── input_cid: <CID of what was evaluated>
├── output: { ... the advisory content ... }
├── confidence: 0.0–1.0 (optional, honest self-assessment)
├── parent: <the chip being advised on>
└── signed by: the LLM's key from its passport
```

The advisory receipt enters the registry through the same door
as everything else: `POST /v1/chips`. It's checked by the same
circuit. It's receipted. It's evidence.

### What this enables

- **Traceability**: "Who suggested this routing?" → check the advisory receipt
- **Accountability**: "The LLM judged wrong" → it's in the chain, move on
- **Governance**: "Can this LLM operate in this tenant?" → check its passport's scope
- **Audit**: "What has this LLM done?" → query all advisory receipts by passport_cid
- **Revocation**: "This LLM is misbehaving" → revoke the passport chip

### The partnership

```text
Human intent
  → LLM advisory (signed, receipted)
    → Deterministic pipeline (RB → Chip → Policy Bit)
      → Receipted outcome

Each part does what it's best at.
Each part signs what it did.
Each part is accountable.
```

---

## D15 — Universal Business Leverage: The Second Work

### The name

**UBL** = Universal Business Leverage.

The leverage comes from two forces combined:

1. **Determinism** — the pipeline, the receipts, the RB-VM, the
   fractal circuit. Content-addressed, signed, verifiable. The math
   works or it doesn't. No ambiguity. No "it depends."

2. **The LLM as an Engine** — not a toy, not a chatbot, not a
   replacement for humans. An engine. Placed where it thrives:
   judging, sorting, suggesting, routing, narrating. Accountable.
   Signed. Passported.

### Why it's leverage

Determinism alone is rigid. It can verify but it can't understand.
It can enforce but it can't advise. It can receipt but it can't explain.

LLMs alone are unreliable. They can understand but they can't prove.
They can advise but they can't enforce. They can explain but they
can't guarantee.

Together: **trustworthy intelligence at scale.**

```text
Determinism provides:        LLM Engine provides:
  - Proof                      - Understanding
  - Enforcement                - Advice
  - Verification               - Explanation
  - Guarantees                 - Judgment
  - Receipts                   - Narration
  - Identity (CID)             - Intent recognition
```

Neither alone is sufficient. Both together is leverage.

### The two works

The first work (LogLine Papers, DOI: 10.5281/zenodo.18644847)
established the theory: ethics is efficient, the file is the identity,
the compiler is governance, the runtime is proof.

The second work (UBL / fractal-byte) builds the machine:

- **NRF-1.1** — byte-level canon (the wire)
- **RB-VM** — Reasoning Bit Virtual Machine (the transistors)
- **Fractal layers** — RB → Chip → Policy Bit (the circuits)
- **One entrance** — receipt as ticket (the gate)
- **LLM Engine** — accountable advisor (the intelligence)
- **AI Passport** — LLM identity, rights, duties (the first app)

The second work is complete when both forces — determinism and the
LLM engine — are fully leveraged. That is Universal Business Leverage.

### The equation

```text
UBL = Deterministic Pipeline × LLM Engine

  where:
    Pipeline = NRF canon → RB-VM → Fractal circuit → Receipt chain
    Engine   = AI Passport → Advisory → Signed → Receipted

  Leverage = Pipeline × Engine > Pipeline + Engine
```

The product is greater than the sum. That's leverage.

---

## D16 — Software as Story

### The insight

We make powerful software by telling stories. This is also what you
learn when you listen to what a transformer has to say.

A transformer predicts the next token by understanding the narrative
so far. It doesn't enumerate edge cases — it follows the story and
knows what comes next.

UBL's architecture is a story:

```text
A chip knocks on the door.
It says what it wants to do.
We check if that's allowed.
We write down what we're about to do.
We do it.
We write down what happened.
```

Six lines. A human can audit it. A machine can enforce it.
A transformer can follow it and know what comes next.

### The receipt chain is a narrative

Each receipt is a sentence. The chain is a paragraph. The chip's
lifecycle is a chapter. The registry is the book.

```text
Receipt₀: "A chip of type ubl/user arrived, requesting creation"
Receipt₁: "Policy circuit evaluated: auth ALLOW, rate-limit ALLOW"
Receipt₂: "WA: we are about to create user 'alice' in tenant 'acme'"
Receipt₃: "Execution: user created, CID assigned"
Receipt₄: "WF: creation succeeded, user registered"
```

This is not a log. This is a story with a beginning (knock),
a middle (check, register, execute), and an end (receipt).
Every story is signed. Every story is verifiable.

### Why transformers thrive here

The LLM Engine's most natural role is **narrator**:

- Read the receipt chain → tell the story of what happened
- Read the chip body → tell the story of what the user meant
- Read the policy graph → tell the story of what's missing
- Read the audit trail → tell the story of who did what and why

Narration is what transformers do best. Not deciding — **narrating**.
The deterministic pipeline produces the facts. The LLM Engine
tells the story. Together: trustworthy intelligence that humans
can actually understand.

### The design principle

When designing a feature, tell the story first:

1. Who is the actor?
2. What do they want to do?
3. What happens if it works?
4. What happens if it doesn't?
5. Who needs to know?

If you can tell the story, you can build the chip. If you can't
tell the story, you don't understand the feature yet.

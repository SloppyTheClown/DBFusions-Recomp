# Design: matched functions that call other guest functions (planned, built and tested 2026-12-16)

Covers: how our code survives a stop inside a callee, how check mode compares without running callees twice.

## How 3dsrecomp + Zakuro call, stop and resume
* A guest call is a C call; the callee returns the value written to pc. `!= link` means it went elsewhere or stopped
  (`RECOMP_STOPPED`). On a stop the whole C stack unwinds; the host later looks up r15 and enters the code there.
  When that callee returns, the host looks up its return address - normally a label in the *generated* caller.
* `Context` is new on every run, so nothing may keep a pointer to it. `ctx->tls` names the guest thread.
* With budget left <= 0, or a block that doesn't fit, the host interprets an instruction at r15, then looks r15 up again.
* Spin detection runs code "on the side" with another `Host` and puts its memory writes back (`run_on_the_side`).

## Designs
| Design | Verdict |
|---|---|
| Return address inside the original function | no: it expects its own registers and stack |
| Run ours on its own host stack (fiber) | no: leaks when a thread dies, `ctx` changes, still needs a return address of ours |
| Undo and restart the caller after a stop | no: callees' effects (system calls, locks) can't be undone |
| **State machine, live values in the guest stack frame** | chosen: nothing of ours is on the host side during a callee |

## Ours
* The C body takes `at` (0 = start, k = after call k) and returns the number of the call it wants made (0 = done).
  `ours_go` makes the call. Live values go to `slot[]` and, before every call, to the guest frame, from sp up:
  64 bytes outgoing arguments, 16 bytes header (magic, function and call number, lr, entry sp), slots, locals.
* All calls use one return address, `GLUE_BACK` = 0x00302664: a lone `bx lr` nothing in code.bin refers to (armlink
  inlined it everywhere), overridden by us. Callee back directly: go on. Any other way (after a stop, or nested, see
  below): that override finds the header at sp and goes on from there. Guest callee-saved registers are never touched.
* A callee the original doesn't branch to was inlined by armcc/armlink: ours inlines it too.

## Check: in step, one segment at a time; callees run once, called by the original
* Entry: ours runs held back up to its first call. The original then runs for real with lr = GLUE_BACK.
* Every callee address gets an override (spy). When the original reaches it: compare target, arguments and memory with
  ours; run it once with lr = GLUE_BACK; on its return run ours' next segment held back; go on in the original.
  Calls through a pointer are caught by a copy of `Host` whose `lookup` returns the spy.
* State is a host-side record per call in progress (key tls + sp), so it survives stops.
* Our locals sit at a made-up address range; a pointer to one that is passed to a callee is paired with the original's
  pointer: the bytes we wrote must match, and afterwards ours reads the real ones.
* The original stopped inside its own segment: another thread may have changed memory. A difference then counts as
  left_midway, not as wrong.
* sabotage flips one bit per segment (call target, argument, write or result, in turn).

## Found while building it
* **The frame must be written before the call, not only after a stop.** A variadic function returns by `ldr pc, [sp], #n`
  (0x372F08). 3dsrecomp treats that as a jump and runs the rest of the caller nested inside the callee, so the caller
  (0x403568) can return to GLUE_BACK while our `ours_go` still waits for it. Without a frame the game jumped to a stale lr
  (crash at 0x403B1C, 24 of 400 random timings, 1 of 40 full runs). With it: 0 of 700. Found with a label trace of
  0x403568's generated C, after `../timing_sweep.sh` showed original and check never crash.
* 3dsrecomp copies a function that is tail-called or fallen into into its caller, so its override is never reached.
  `../split_at_overrides.py` patches a COPY of 3dsrecomp to end functions at overridden addresses (`../build_tool.sh`).
* GLUE_BACK with no budget left is safe: the host gives a fresh budget per step, and the override charges at least 1.
* Held-back code whose write log overflowed reads zeros, so list walks may never end: `GIVE_UP` in every block.
* After the host stops the original in its own code, it goes on with its own lookup table: a call through a pointer is then
  missed until the next call we see. A function calling itself through a pointer is a loop inside the recompiled code
  (0x5170A4, 0x5170D0). Both count as left_midway.
* armlink turns a final jump to the very next function into a NOP: treated as a call.
* **A source can match byte for byte and still not run elsewhere**: a callee declared with too few parameters gets its
  argument from a leftover register in the original. `callee_reads.py` finds registers a callee reads before writing that
  the source doesn't pass; such functions are "check only" (in `ours` mode the original runs), like those whose source has
  no `return` although the caller uses the result. Lists: `check_only_2026-12-16.txt`, `refused_2026-12-16.txt`.
  Static test: may report too many, and does not look behind pointer calls.
* Some "functions" are pieces of a bigger one that use the caller's frame (0x35FF88): refused.

## Settings at run time (environment)
| Variable | Meaning |
|---|---|
| `FUSIONS_OVERRIDE` | original, check, ours, sabotage |
| `FUSIONS_OVERRIDE_LOG` | file for the statistics per function (`../stats.py` sums them) |
| `FUSIONS_OVERRIDE_STOP=n` | force a stop in every n-th callee call. The rest of the time slice is lost, so game timing changes a lot. In `original` mode: at every n-th override entry (n < 3 gets nowhere) |
| `FUSIONS_OVERRIDE_STOP_ONLY=a-b` | only forced stops a to b; the last 40 of a finite range are printed |
| `FUSIONS_OVERRIDE_RANGE=a-b` | only these entries of `glue_functions` run as ours (halving for a culprit; also changes the stop pattern) |
| `FUSIONS_OVERRIDE_WATCH=hex,hex,..` | up to 8 guest words; prints when we first see each change |

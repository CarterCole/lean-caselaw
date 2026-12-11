import Caselaw.KeyTree
import Caselaw.Court

/-!
# Cases, and citations from them

A *case* is one decision: a CourtListener opinion cluster (the majority,
any concurrences and dissents together). It is keyed by the cluster's id,
which is how CourtListener links to it:
`https://www.courtlistener.com/opinion/<key>/`.

A case's citations of other cases are a list of keys; `citesResolve` checks
that each names a case in the index. A case's citations of statutes are kept
as `StatuteCite`s, to be checked against the statute corpora.
-/

namespace Caselaw

/-- CourtListener's precedential status. -/
inductive Status where
  | published | unpublished | errata | separate | inChambers | relatingTo | unknown
  deriving DecidableEq, Repr, Inhabited

structure Case where
  /-- CourtListener's cluster id. -/
  key : Nat
  /-- Position of the court in the court list. -/
  court : Nat
  filed : LawCore.Day
  status : Status := .published
  deriving Repr

/-- Citations made by one case: its key and the keys of the cases it cites. -/
abbrev Cites := Nat × List Nat

/-- Citations packed into one list of numbers, which Lean elaborates far
faster than a list of pairs: a citing key, how many cases it cites, their
keys; then the next citing case. `unpack` reads it back; the kernel runs it. -/
def unpack (xs : List Nat) : List Cites := go xs.length xs
where
  go : Nat → List Nat → List Cites
    | fuel + 1, a :: n :: rest => (a, rest.take n) :: go fuel (rest.drop n)
    | _, _ => []

example : unpack [7, 2, 1, 3, 9, 1, 4] = [(7, [1, 3]), (9, [4])] := by decide

/-- Every citing case and every cited case is in the index. -/
def citesResolve (index : KIndex Case) (cs : List Cites) : Bool :=
  cs.all fun (a, bs) => index.has Case.key a && bs.all (index.has Case.key)

theorem citesResolve_sound {index : KIndex Case} {cs : List Cites} (h : citesResolve index cs = true) :
    ∀ c ∈ cs, (∃ a ∈ index.toList, a.key = c.1) ∧ ∀ b ∈ c.2, ∃ a ∈ index.toList, a.key = b := by
  intro c hc
  have h1 := List.all_eq_true.1 h c hc
  simp only [Bool.and_eq_true, List.all_eq_true] at h1
  exact ⟨KIndex.has_sound _ h1.1, fun b hb => KIndex.has_sound _ (h1.2 b hb)⟩

/-- A case cites a section of a code `count` times. `code` is the code's
two-letter abbreviation as the Texas Legislature writes it (`PE`, `GV`,
`CN` for the Constitution); `sec` is `LawCore.keyOf` of the section's
label, so it compares with the statute corpora's keys directly. -/
structure StatuteCite where
  code : String
  sec : Nat
  count : Nat
  deriving Repr

/-- Statute citations made by one case. -/
abbrev StatuteCites := Nat × List StatuteCite

/-- Every case that cites a statute is in the index. -/
def statuteCitersExist (index : KIndex Case) (cs : List StatuteCites) : Bool :=
  cs.all fun (a, _) => index.has Case.key a

theorem statuteCitersExist_sound {index : KIndex Case} {cs : List StatuteCites}
    (h : statuteCitersExist index cs = true) : ∀ c ∈ cs, ∃ a ∈ index.toList, a.key = c.1 :=
  fun c hc => KIndex.has_sound _ (List.all_eq_true.1 h c hc)

/-- Every case in a shard names a court that exists, and the shard is a search tree. -/
def shardOk (courts : Nat) (t : KTree Case) : Bool :=
  t.ordered Case.key && t.toList.all (·.court < courts)

end Caselaw

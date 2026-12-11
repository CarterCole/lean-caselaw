import LawCore

/-!
# Courts

A court as CourtListener records it: its id (`texcrimapp`), its name, the
kind of court (`Jurisdiction`, CourtListener's own codes), the court it sits
under if any, and the years it sat.

The generator lists courts so that a court's parent comes before it
(`parentsBefore`). Then following parents always moves to an earlier
position, so no court is its own ancestor (`Ancestor.irrefl`).
-/

namespace Caselaw

/-- CourtListener's jurisdiction codes, for the kinds of court that occur. -/
inductive Jurisdiction where
  /-- A state's court of last resort. -/
  | stateSupreme
  /-- A state intermediate appellate court. -/
  | stateAppellate
  /-- A state trial court. -/
  | stateTrial
  /-- A special state court (a commission, a review tribunal). -/
  | stateSpecial
  /-- A state attorney general's opinions. -/
  | stateAG
  | federalAppellate | federalDistrict | federalBankruptcy | federalSpecial
  | other
  deriving DecidableEq, Repr, Inhabited

/-- Where the kind of court sits in the hierarchy, as `lean-law-core` names it. -/
def Jurisdiction.level : Jurisdiction → Option LawCore.CourtLevel
  | .stateSupreme => some .highest
  | .stateAppellate | .federalAppellate => some .appellate
  | .stateTrial | .federalDistrict | .federalBankruptcy => some .trial
  | _ => none

structure Court where
  /-- CourtListener's id, e.g. `texcrimapp`. -/
  id : String
  name : String
  jurisdiction : Jurisdiction
  /-- Position of the court it sits under, in the same list. -/
  parent : Option Nat := none
  start? : Option LawCore.Day := none
  end? : Option LawCore.Day := none
  deriving Repr

/-- Every court's parent comes earlier in the list. -/
def parentsBefore (courts : List Court) : Bool :=
  go 0 courts
where
  go : Nat → List Court → Bool
    | _, [] => true
    | i, c :: cs => (match c.parent with | none => true | some p => p < i) && go (i + 1) cs

/-- The parent of the court at position `i`. -/
def parentOf (courts : List Court) (i : Nat) : Option Nat :=
  (LawCore.nth courts i).bind (·.parent)

/-- `Ancestor courts i j`: following parents from court `i` reaches court `j`. -/
inductive Ancestor (courts : List Court) : Nat → Nat → Prop
  | parent {i j} : parentOf courts i = some j → Ancestor courts i j
  | trans {i j k} : Ancestor courts i j → parentOf courts j = some k → Ancestor courts i k

theorem parentsBefore.go_lt {courts : List Court} :
    ∀ {start : Nat} {i p : Nat}, parentsBefore.go start courts = true →
      (LawCore.nth courts i).bind (·.parent) = some p → p < start + i := by
  induction courts with
  | nil => intro _ _ _ _ h; simp [LawCore.nth] at h
  | cons c cs ih =>
    intro start i p hgo h
    simp only [parentsBefore.go, Bool.and_eq_true] at hgo
    cases i with
    | zero =>
      simp only [LawCore.nth, Option.bind_some] at h
      have := hgo.1
      rw [h] at this
      simpa using this
    | succ n =>
      simp only [LawCore.nth] at h
      have := ih hgo.2 h
      omega

theorem parent_lt {courts : List Court} (h : parentsBefore courts = true) {i j : Nat}
    (hp : parentOf courts i = some j) : j < i := by
  have := parentsBefore.go_lt (start := 0) h hp
  omega

theorem Ancestor.lt {courts : List Court} (h : parentsBefore courts = true) {i j : Nat}
    (a : Ancestor courts i j) : j < i := by
  induction a with
  | parent hp => exact parent_lt h hp
  | trans _ hp ih => have := parent_lt h hp; omega

/-- No court is its own ancestor. -/
theorem Ancestor.irrefl {courts : List Court} (h : parentsBefore courts = true) (i : Nat) :
    ¬ Ancestor courts i i :=
  fun a => Nat.lt_irrefl _ (a.lt h)

end Caselaw

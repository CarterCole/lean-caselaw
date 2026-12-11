/-!
# Search trees the kernel can look things up in

The statute corpora check a reference by a position hint: the generator
records where the target sits, and the kernel walks a list to that place.
That costs a list walk per reference. It is fine for the 125,000 references in
the Texas codes, and too slow for the 3.8 million citations between Texas
cases.

Here the records themselves are stored as a balanced binary search tree keyed
by a number, written out as a literal by the generator. A lookup costs about
20 comparisons. A `KIndex` puts many such trees (one per shard file) under one
tree of separators, so no single file holds them all.

Lookups are sound without any assumption about the tree: if `find?` returns
a record, that record is in the tree and has the key asked for
(`KTree.find?_mem`, `KIndex.find?_mem`). Whether the tree is *ordered*
only matters for finding everything that is there, and the generated files
check that separately (`KTree.ordered`).
-/

namespace Caselaw

/-- A binary tree of records. -/
inductive KTree (α : Type) where
  | leaf
  | node (l : KTree α) (a : α) (r : KTree α)
  deriving Repr

namespace KTree

variable {α : Type} (key : α → Nat)

/-- The records in order (left, node, right). -/
def toList : KTree α → List α
  | leaf => []
  | node l a r => toList l ++ a :: toList r

/-- Search by key. -/
def find? (x : Nat) : KTree α → Option α
  | leaf => none
  | node l a r =>
    if x < key a then find? x l
    else if key a < x then find? x r
    else some a

theorem find?_mem {x : Nat} : ∀ {t : KTree α} {a : α}, t.find? key x = some a → a ∈ t.toList ∧ key a = x
  | leaf, _, h => by simp [find?] at h
  | node l b r, a, h => by
    unfold find? at h
    split at h
    · have ⟨hm, hk⟩ := find?_mem h
      exact ⟨by simp [toList, hm], hk⟩
    · split at h
      · have ⟨hm, hk⟩ := find?_mem h
        exact ⟨by simp [toList, hm], hk⟩
      · rename_i h1 h2
        simp only [Option.some.injEq] at h
        subst h
        exact ⟨by simp [toList], by omega⟩

/-- Keys strictly increase from left to right, so each key occurs once. -/
def increasing : List Nat → Bool
  | a :: b :: rest => a < b && increasing (b :: rest)
  | _ => true

/-- The tree is a search tree: its keys, in order, strictly increase. -/
def ordered (t : KTree α) : Bool := increasing (t.toList.map key)

end KTree

/-- Many trees (one per shard) under a tree of separators: everything in
`l` has a key below `sep`, everything in `r` a key of at least `sep`. -/
inductive KIndex (α : Type) where
  | leaf (t : KTree α)
  | node (l : KIndex α) (sep : Nat) (r : KIndex α)

namespace KIndex

variable {α : Type} (key : α → Nat)

def toList : KIndex α → List α
  | leaf t => t.toList
  | node l _ r => toList l ++ toList r

def find? (x : Nat) : KIndex α → Option α
  | leaf t => t.find? key x
  | node l s r => if x < s then find? x l else find? x r

theorem find?_mem {x : Nat} : ∀ {i : KIndex α} {a : α}, i.find? key x = some a → a ∈ i.toList ∧ key a = x
  | leaf t, _, h => KTree.find?_mem key h
  | node l s r, a, h => by
    unfold find? at h
    split at h
    · have ⟨hm, hk⟩ := find?_mem h
      exact ⟨by simp [toList, hm], hk⟩
    · have ⟨hm, hk⟩ := find?_mem h
      exact ⟨by simp [toList, hm], hk⟩

/-- `x` is the key of some record in the index. -/
def has (i : KIndex α) (x : Nat) : Bool := (i.find? key x).isSome

theorem has_sound {i : KIndex α} {x : Nat} (h : i.has key x = true) : ∃ a ∈ i.toList, key a = x := by
  unfold has at h
  cases hf : i.find? key x with
  | none => simp [hf] at h
  | some a => exact ⟨a, (find?_mem key hf).1, (find?_mem key hf).2⟩

end KIndex

end Caselaw

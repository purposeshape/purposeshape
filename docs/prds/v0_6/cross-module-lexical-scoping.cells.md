# Cross-module lexical scoping: cell catalogue

This file belongs to `docs/prds/v0_6/cross-module-lexical-scoping.md` ("the PRD"). Each cell is a small multi-file Reify program with one command, what that command printed when the catalogue was generated, and what the PRD's rule requires. The PRD's section 7 says how the cells are used; its section 8 names the task behind each owner label.

- **Observed** is copied from a run of `reify` built from main on 2026-12-06 (before task #5525). The lines shown are the ones that decide the cell; the `W_MODULE_DECL_MISSING` warning is left out. It is a dated record: do not re-measure it here.
- **Required** is what the rule requires. It was worked out from the rule, not run.
- **Owner** is the PRD task that makes the cell pass (a Greek label), an existing task number, or `-` for a control that must keep passing.
- In the cell titles, "library" is the imported module and "importer" is the module that imports it.

85 cells. By owner: #10580 2, - 7, β 11, γ 5, δ 6, ε 4, ι 21, κ 10, λ 10, μ 2, ξ 5, ο 2.

## F-01. An imported function and an imported structure call their module's private function

Kind: hidden. Owner: β. Command: `reify eval main_hidden.ri`

`main_hidden.ri`:
```
import nmod

structure def Entry {
    let a = api(1.0)
    sub s : S
    let b = s.v
}
```

`nmod.ri`:
```
module nmod

fn helper(x: Real) -> Real { x * 10.0 }

pub fn api(x: Real) -> Real { helper(x) }

pub structure def S {
    let v = helper(1.0)
}
```

**Observed:** exit 0.
```
Entry.a = undef
S.v = undef
```

**Required:** `Entry.a = 10` and `S.v = 10`.

## F-02. The importer defines a function with the private helper's name

Kind: capture. Owner: β. Command: `reify eval main.ri`

`main.ri`:
```
import nmod

fn helper(x: Real) -> Real { x * 1000.0 }

structure def Entry {
    let a = api(1.0)
    sub s : S
    let b = s.v
}
```

`nmod.ri`:
```
module nmod

fn helper(x: Real) -> Real { x * 10.0 }

pub fn api(x: Real) -> Real { helper(x) }

pub structure def S {
    let v = helper(1.0)
}
```

**Observed:** exit 0.
```
Entry.a = 1000
S.v = 1000
```

**Required:** `Entry.a = 10` and `S.v = 10`: the importer's `helper` is not the library's.

## F-03. An imported function calls a function of a module only it imports

Kind: two-hop. Owner: β. Command: `reify eval main.ri`

`main.ri`:
```
import nmod

structure def Entry {
    let a = api(1.0)
    sub s : S
    let b = s.v
}
```

`nmod.ri`:
```
module nmod

import pmod

pub fn api(x: Real) -> Real { pf(x) }

pub structure def S {
    let v = pf(1.0)
}
```

`pmod.ri`:
```
module pmod

pub fn pf(x: Real) -> Real { x * 7.0 }
```

**Observed:** exit 0.
```
Entry.a = undef
S.v = undef
```

**Required:** `Entry.a = 7` and `S.v = 7`.

## F-04. An earlier import exports a function with the helper's name

Kind: capture. Owner: β. Command: `reify eval main.ri`

`main.ri`:
```
import amod
import nmod

structure def Entry {
    let a = api(1.0)
    sub s : S
    let b = s.v
}
```

`amod.ri`:
```
module amod

pub fn helper(x: Real) -> Real { x * 1000000.0 }
```

`nmod.ri`:
```
module nmod

fn helper(x: Real) -> Real { x * 10.0 }

pub fn api(x: Real) -> Real { helper(x) }

pub structure def S {
    let v = helper(1.0)
}
```

**Observed:** exit 0.
```
Entry.a = 1000000
S.v = 1000000
```

**Required:** `Entry.a = 10` and `S.v = 10`.

## F-05. A trait method called on an imported structure

Kind: hidden. Owner: β. Command: `reify eval main.ri`

`main.ri`:
```
import nmod

structure def Entry {
    sub u : Use
    let v = u.v
    sub q : Pad
    let w = q.(Tr::f)()
}
```

`nmod.ri`:
```
module nmod

pub trait Tr {
    fn f(self) -> Real { 0.0 }
}

pub structure def Pad : Tr {
    fn f(self) -> Real { 7.0 }
}

pub structure def Use {
    sub p : Pad
    let v = p.(Tr::f)()
}
```

**Observed:** exit 0.
```
Entry.u.v = undef
Entry.w = undef
```

**Required:** `Entry.u.v = 7` and `Entry.w = 7`.

## F-06. An imported structure's parameter default calls its module's function

Kind: capture. Owner: β. Command: `reify eval main.ri`

`main.ri`:
```
import libd

fn helper(x: Real) -> Real { x * 1000.0 }

structure def S {
    sub p = Plain()
    let kk = p.k
}
```

`libd.ri`:
```
module libd

fn helper(x: Real) -> Real { x * 10.0 }

pub structure def Plain {
    param k : Real = helper(3.0)
}
```

**Observed:** exit 0.
```
S.kk = 3000
```

**Required:** `S.kk = 30`.

## F-07. A generic imported structure's body calls its module's function

Kind: capture. Owner: β. Command: `reify eval main.ri`

`main.ri`:
```
import libb

fn helper(x: Real) -> Real { x * 1000.0 }

structure def S {
    sub b = Box<ORing>()
    let ww = b.w
}
```

`libb.ri`:
```
module libb

fn helper(x: Real) -> Real { x * 10.0 }

pub trait Seal { param thickness : Length }
pub structure def ORing : Seal { param thickness : Length = 3mm }

pub structure def Box<T: Seal> {
    param n : Int = 1
    let w = helper(3.0)
}
```

**Observed:** exit 0.
```
S.ww = 3000
```

**Required:** `S.ww = 30`.

## F-08. A plain and a generic imported function call their module's function

Kind: capture. Owner: β. Command: `reify eval main.ri`

`main.ri`:
```
import libg

fn helper(x: Real) -> Real { x * 1000.0 }

structure def S {
    let a = calc()
    let b = gen(1.0)
}
```

`libg.ri`:
```
module libg

fn helper(x: Real) -> Real { x * 10.0 }

pub fn calc() -> Real { helper(3.0) }
pub fn gen<T>(a: T) -> Real { helper(3.0) }
```

**Observed:** exit 0.
```
S.a = 3000
S.b = 3000
```

**Required:** `S.a = 30` and `S.b = 30`.

## F-09. The helper is `pub` and the importer defines the same name

Kind: capture. Owner: β. Command: `reify eval main.ri`

`main.ri`:
```
module main
import nmod
fn helper(x: Real) -> Real { x * 1000.0 }
structure def Entry { let a = api(1.0) }
```

`nmod.ri`:
```
module nmod
pub fn helper(x: Real) -> Real { x * 10.0 }
pub fn api(x: Real) -> Real { helper(x) }
```

**Observed:** exit 0.
```
Entry.a = 1000
warning: function 'helper' declared in both 'main' and 'nmod'; first-wins: 'main' binds
```

**Required:** `Entry.a = 10`. The importer's own calls to `helper` still bind the importer's (local first), and the collision warning stays.

## F-10. A trait's static function, called by an importer, calls its module's private function

Kind: hidden. Owner: β. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib
fn helper(x: Real) -> Real { x * 1000.0 }
structure def Entry {
    let a = Maker::make(3.0)
}
```

`lib.ri`:
```
module lib
fn helper(x: Real) -> Real { x * 10.0 }
pub trait Maker {
    fn make(x: Real) -> Real { helper(x) }
}
structure def LocalEntry { let a = Maker::make(3.0) }
```

**Observed:** exit 0.
```
Entry.a = undef
```

**Required:** `Entry.a = 30`. Task ξ must keep this passing: the static function of a `pub` trait is visible to an importer (C-V1).

## F-11. An imported function's parameter default calls its module's private function

Kind: capture. Owner: β. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib
fn helper(x: Real) -> Real { x * 1000.0 }
structure def Entry {
    let a = api(1.0)
}
```

`lib.ri`:
```
module lib
fn helper(x: Real) -> Real { x * 10.0 }
pub fn api(x: Real, k: Real = helper(3.0)) -> Real { x * k }
```

**Observed:** exit 0.
```
Entry.a = 3000
```

**Required:** `Entry.a = 30`.

## F-12. The entry's own `@test_eval` call, with a same-named private function in an import (control)

Kind: control. Owner: -. Command: `reify eval main.ri`

`main.ri`:
```
module main
import liba
fn helper(x: Real) -> Real { x * 1000.0 }
@test_eval(helper(3.0)) structure def Mine { param d : Real = 0 }
structure def H { sub m = Mine() }
```

`liba.ri`:
```
module liba
fn helper(x: Real) -> Real { x * 10.0 }
pub fn api(x: Real) -> Real { helper(x) }
```

**Observed:** exit 0.
```
H.m = Mine { d: 0 }
```

**Required:** Unchanged: `H.m = Mine { d: 0 }`, exit 0. The entry's call binds the entry's `helper`.

## S-01. The importer defines a structure with the name of a library's private sub-component target

Kind: capture. Owner: ο. Command: `reify eval main.ri`

`main.ri`:
```
import nmod

structure def Inner {
    param k : Real = 1000.0
    let tag = 2.0
}

structure def Entry {
    sub o : Outer
    let got = o.got
}
```

`nmod.ri`:
```
module nmod

structure def Inner {
    param k : Real = 10.0
    let tag = 1.0
}

pub structure def Outer {
    sub i = Inner()
    let got = i.tag
}
```

**Observed:** exit 0.
```
Entry.got = 2
Entry.o.i = Inner { k: 1000, tag: 2 }
```

**Required:** While the old engine evaluates: `reify check` and `reify eval` exit 1 with an Error that names the sub-component `i` of `Outer`, the structure the library bound (`nmod`'s `Inner`) and the one the engine would build (`main`'s `Inner`). On the new engine: `Entry.got = 1`.

## S-02. A library's sub-component target is private and the importer has none of that name

Kind: hidden. Owner: #10580. Command: `reify eval main_hidden.ri`

`main_hidden.ri`:
```
import nmod

structure def Entry {
    sub o : Outer
    let got = o.got
}
```

`nmod.ri`:
```
module nmod

structure def Inner {
    param k : Real = 10.0
    let tag = 1.0
}

pub structure def Outer {
    sub i = Inner()
    let got = i.tag
}
```

**Observed:** exit 1.
```
Entry.got = undef
error: sub-component "i" references unknown structure "Inner"
error: unresolvable nested sub-component read: let "Entry.o.got" is undefined because it reads "Entry.o.i.__self" (target structure not found in this module or the stdlib prelude), which structure "Outer" does not elaborate at instance scope
```

**Required:** `Entry.got = 1`. The old engine cannot do this (decision D-9); it stays the loud error shown until the engine switch.

## S-03. A library's sub-component target comes from a module only the library imports

Kind: two-hop. Owner: #10580. Command: `reify eval main.ri`

`main.ri`:
```
import nmod

structure def Entry {
    sub o : Outer
    let got = o.got
}
```

`nmod.ri`:
```
module nmod

import pmod

pub structure def Outer {
    sub i = Inner()
    let got = i.tag
}
```

`pmod.ri`:
```
module pmod

pub structure def Inner {
    let tag = 1.0
}
```

**Observed:** exit 1.
```
Entry.got = undef
error: sub-component "i" references unknown structure "Inner"
error: unresolvable nested sub-component read: let "Entry.o.got" is undefined because it reads "Entry.o.i.__self" (target structure not found in this module or the stdlib prelude), which structure "Outer" does not elaborate at instance scope
```

**Required:** `Entry.got = 1`. Same limit as S-02.

## S-04. A value constructor in a library's structure (control)

Kind: control. Owner: -. Command: `reify eval main.ri`

`main.ri`:
```
import nmod

structure def Inner {
    param k : Real = 1000.0
    let tag = k + 2.0
}

structure def Entry {
    sub o : Outer
    let got = o.got
}
```

`nmod.ri`:
```
module nmod

structure def Inner {
    param k : Real = 10.0
    let tag = k + 1.0
}

pub structure def Outer {
    let i = Inner()
    let got = i.tag
}
```

**Observed:** exit 0.
```
Entry.got = 11
```

**Required:** Unchanged: `Entry.got = 11`. A value constructor is resolved where it is compiled.

## S-05. A generic library structure has a private sub-component target and the importer has that name

Kind: capture. Owner: ο. Command: `reify eval main.ri`

`main.ri`:
```
module main
import libb
structure def Inner { param k : Real = 1000.0
  let tag = 2.0 }
structure def Entry {
    sub b = Box<ORing>()
    let got = b.got
}
```

`libb.ri`:
```
module libb
structure def Inner { param k : Real = 10.0
  let tag = 1.0 }
pub trait Seal { param thickness : Length }
pub structure def ORing : Seal { param thickness : Length = 3mm }
pub structure def Box<T: Seal> {
    sub i = Inner()
    let got = i.tag
}
```

**Observed:** exit 0.
```
Entry.b.i = Inner { k: 1000, tag: 2 }
Entry.got = 2
```

**Required:** While the old engine evaluates: the Error of S-01, naming `libb`'s `Inner` and `main`'s. The instantiated copy of `Box` belongs to `libb` (C-I12). On the new engine: `Entry.got = 1`.

## T-01. The importer's enum has the name of a library's private enum: comparison and match

Kind: capture. Owner: γ. Command: `reify check main.ri`

`main.ri`:
```
import nmod

enum Grade { Hard, Brittle }

structure def Entry {
    sub s : S
    let n = s.n
    let same = s.g == Grade.Hard
    let m = match s.g { Hard => 10.0, Brittle => 20.0 }
}
```

`nmod.ri`:
```
module nmod

enum Grade { Soft, Hard }

pub structure def S {
    let g = Grade.Hard
    let n = match g { Soft => 1.0, Hard => 2.0 }
}
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** Two Errors at the importer, each naming both enums with their modules: `==` compares `nmod`'s `Grade` with `main`'s `Grade` (decision D-13), and the match's arms are not `nmod`'s variants. Exit 1.

## T-02. The importer's enum satisfies a trait requirement typed with the library's enum

Kind: capture. Owner: γ. Command: `reify check main.ri`

`main.ri`:
```
module main
import lib

enum Grade { Hard, Soft }

structure def Pad : Has { param g : Grade = Grade.Hard }
structure def Entry {
    sub pad = Pad()
    let c = pad.code
}
```

`lib.ri`:
```
module lib

enum Grade { Soft, Hard }

pub trait Has {
    param g : Grade
    let code = match g { Soft => 1.0, Hard => 2.0 }
}
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** An Error: the conformer's `g` has `main`'s `Grade`, the trait requires `lib`'s. Exit 1.

## T-03. The importer's structure is passed where a library parameter has the library's private structure type

Kind: capture. Owner: δ. Command: `reify check main.ri`

`main.ri`:
```
import nmod

structure def Inner {
    param k : Real = 1000.0
}

structure def Entry {
    sub mine : Inner
    let a = api(mine)
    sub h = Holder(p: mine)
    let g = h.got
}
```

`nmod.ri`:
```
module nmod

structure def Inner {
    param k : Real = 10.0
}

pub fn api(x: Inner) -> Real { x.k * 2.0 }

pub structure def Holder {
    param p : Inner
    let got = p.k
}
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** A type Error at the importer's call and construction, naming both structures with their modules. Exit 1.

## T-04. The importer's trait satisfies a library function's trait-object parameter

Kind: capture. Owner: δ. Command: `reify check main.ri`

`main.ri`:
```
import nmod

trait Tr {
    param z : Real
}

structure def Pad : Tr {
    param z : Real = 3.0
}

structure def Plain {
    param q : Real = 3.0
}

structure def Entry {
    sub p : Pad
    let a = api(p)
}
```

`nmod.ri`:
```
module nmod

trait Tr {
    param k : Real
}

pub fn api(x: Tr) -> Real { 2.0 }
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** An Error: `Pad` does not conform to `nmod`'s `Tr`. Exit 1.

## T-05. The importer's trait satisfies a generic structure's bound

Kind: capture. Owner: δ. Command: `reify check main.ri`

`main.ri`:
```
import libb

trait Seal { param color : Int }
structure def Mine : Seal { param color : Int = 1 }

structure def S {
    sub b = Box<Mine>()
}
```

`libb.ri`:
```
module libb

pub trait Seal { param thickness : Length }

pub structure def Box<T: Seal> {
    param n : Int = 1
}
```

**Observed:** exit 0.
```
All constraints satisfied.
warning: trait 'Seal' declared in both 'main' and 'libb'; first-wins: 'main' binds
```

**Required:** An Error: type argument `Mine` does not satisfy bound `Seal` (`libb`'s) on `T` of `Box`. Exit 1.

## T-06. The importer's trait satisfies a generic function's bound

Kind: capture. Owner: δ. Command: `reify eval main.ri`

`main.ri`:
```
import libf

trait Seal { param color : Int }
structure def Mine : Seal { param color : Int = 1 }

structure def S {
    sub m = Mine()
    let r = pick(m)
}
```

`libf.ri`:
```
module libf

pub trait Seal { param thickness : Length }

pub fn pick<T: Seal>(x: T) -> Real { 1.0 }
```

**Observed:** exit 0.
```
S.r = 1
warning: trait 'Seal' declared in both 'main' and 'libf'; first-wins: 'main' binds
```

**Required:** An Error: type argument `Mine` does not satisfy bound `Seal` (`libf`'s) on `T` of `pick`. Exit 1.

## T-07. The importer's trait satisfies a trait's type-parameter bound

Kind: capture. Owner: δ. Command: `reify check main_cap.ri`

`main_cap.ri`:
```
module main_cap
import lib

trait Rigid { }

structure def Bolt : Rigid { }
structure def Box : Container<Bolt> { }
```

`lib.ri`:
```
module lib

trait Rigid { param mass : Real }

pub trait Container<T: Rigid> { }
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** An Error: the type argument does not satisfy bound `Rigid` (`lib`'s) on `T` of `Container`. Exit 1.

## T-08. The importer's structure satisfies a trait's required sub-component

Kind: capture. Owner: δ. Command: `reify eval main_cap.ri`

`main_cap.ri`:
```
module main_cap
import lib

structure def Hole { param d : Real = 2.0 }

structure def S : Drilled { sub h : Hole }
structure def Entry {
    sub s = S()
}
```

`lib.ri`:
```
module lib

pub structure def Hole { param d : Real = 1.0 }

pub trait Drilled {
    sub h : Hole
}
```

**Observed:** exit 0.
```
S.h = Hole { d: 2 }
warning: structure 'Hole' declared in both 'main_cap' and 'lib'; first-wins: 'main_cap' binds
```

**Required:** An Error: the requirement names `lib`'s `Hole`. Exit 1.

## T-09. The importer's trait replaces a library trait's private parent

Kind: capture. Owner: ι. Command: `reify eval main_cap.ri`

`main_cap.ri`:
```
module main_cap
import lib

trait Base { let k = 2.0 }

structure def S : Derived { }
structure def Entry {
    sub s = S()
    let fk = s.k
}
```

`lib.ri`:
```
module lib

trait Base { let k = 1.0 }

pub trait Derived : Base { }
```

**Observed:** exit 0.
```
Entry.fk = 2
```

**Required:** `Entry.fk = 1`.

## T-10. A library trait's parent comes from a module only the library imports

Kind: two-hop. Owner: ι. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib

structure def S : Derived { }
structure def Entry {
    sub s = S()
    let fk = s.k
}
```

`lib.ri`:
```
module lib
import p

pub trait Derived : Base { }
structure def Local : Derived { }
```

`p.ri`:
```
module p

pub trait Base { let k = 1.0 }
```

**Observed:** exit 1.
```
error: unresolved trait: 'Base'
error: structure 'S' has no member 'k'
```

**Required:** `Entry.fk = 1`.

## T-11. `==` between the importer's enum and a value of a library's same-named private enum

Kind: capture. Owner: γ. Command: `reify eval main.ri`

`main.ri`:
```
import nmod
enum Grade { Hard, Brittle }
structure def Entry {
    sub s : S
    let same = s.g == Grade.Hard
}
```

`nmod.ri`:
```
module nmod
enum Grade { Soft, Hard }
pub structure def S { let g = Grade.Hard }
```

**Observed:** exit 0.
```
Entry.same = true
```

**Required:** A compile Error: `==` between values of two different enum types (decision D-13). Exit 1.

## T-12. `==` between two different enums of one module

Kind: definition-site. Owner: γ. Command: `reify check main.ri`

`main.ri`:
```
module main
enum Grade { Soft, Hard }
enum Other { Hard, Brittle }
structure def S { let g = Grade.Hard }
structure def Entry {
    sub s : S
    let same = s.g == Other.Hard
    let same2 = Grade.Hard == Other.Hard
}
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** A compile Error on both comparisons: `Grade` and `Other` are different enum types (decision D-13). Exit 1.

## T-13. The importer's match on an enum of a module two imports away is not exhaustive

Kind: two-hop. Owner: γ. Command: `reify check main.ri`

`main.ri`:
```
module main
import nmod
structure def Entry {
    sub s : S
    let m = match s.e { A => 1.0 }
}
```

`nmod.ri`:
```
module nmod
import pmod
pub structure def S { param e : E = E.B }
```

`pmod.ri`:
```
module pmod
pub enum E { A, B, C }
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** `non-exhaustive match on 'E': missing variant(s) B, C`. Exit 1.

## D-01. A default function's return type names its module's private alias

Kind: hidden. Owner: ε. Command: `reify check main.ri`

`main.ri`:
```
module main
import lib

structure def Pad : Scored { }
structure def Entry {
    sub pad = Pad()
    let fla = pad.la
    let ff = pad.(Scored::f)()
}
```

`lib.ri`:
```
module lib

type Score = Length

pub trait Scored {
    param s : Score = 1mm
    let la : Score = 2mm
    fn f(self) -> Score { 3mm }
}

structure def Local : Scored { }
structure def LocalEntry {
    sub l = Local()
    let lf = l.(Scored::f)()
}
```

**Observed:** exit 1.
```
error: unresolved return type: Score
```

**Required:** No Error from the default's signature; `All constraints satisfied.`

## D-02. A default function's parameter type names its module's private alias

Kind: hidden. Owner: ε. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib

structure def Pad : Scored { }
structure def Entry {
    sub pad = Pad()
    let fg = pad.(Scored::g)(4mm)
}
```

`lib.ri`:
```
module lib

type Score = Length

pub trait Scored {
    fn g(self, x: Score) -> Length { x }
}
```

**Observed:** exit 1.
```
error: unresolved type: Score
error: no associated function overload of 'Scored::g' matches argument types (Scalar[m])
```

**Required:** `Entry.fg = 0.004 m`.

## D-03. The importer defines an alias with the name used in a default function's parameter type

Kind: capture. Owner: ε. Command: `reify check main.ri`

`main.ri`:
```
module main
import lib

type Score = Real

structure def Pad : Scored { }
structure def Entry {
    sub pad = Pad()
    let fg = pad.(Scored::g)(4mm)
}
```

`lib.ri`:
```
module lib

type Score = Length

pub trait Scored {
    fn g(self, x: Score) -> Length { x }
}
```

**Observed:** exit 1.
```
warning: associated function 'g' declares return type `Scalar[m]` but its body produces `Real`
error: no associated function overload of 'Scored::g' matches argument types (Scalar[m])
```

**Required:** No Error and no return-type warning.

## D-04. A default function's signature names an enum of a module only the trait's module imports

Kind: two-hop. Owner: ε. Command: `reify check main.ri`

`main.ri`:
```
module main
import lib

structure def Pad : Graded { }
```

`lib.ri`:
```
module lib
import p

pub trait Graded {
    fn f(self, g: Grade) -> Real { 1.0 }
}
structure def Local : Graded { }
```

`p.ri`:
```
module p

pub enum Grade { Soft, Hard }
```

**Observed:** exit 1.
```
error: unresolved type: Grade
```

**Required:** No Error.

## D-05. Trait defaults use their module's private unit

Kind: hidden. Owner: ι. Command: `reify check main.ri`

`main.ri`:
```
module main
import lib

structure def Pad : Timed { }
structure def Entry {
    sub pad = Pad()
    let flu = pad.lu
    let fla = pad.la
}
```

`lib.ri`:
```
module lib

unit fortnight : Time = 1209600.0

pub trait Timed {
    param pt : Time = 2fortnight
    let lu = 2fortnight
    let la : Time = 2fortnight
    constraint 2fortnight > 1s
}

structure def Local : Timed { }
structure def LocalEntry {
    sub l = Local()
    let lu2 = l.lu
}
```

**Observed:** exit 1.
```
error: unknown unit: fortnight
error: type mismatch for trait let 'la': annotation expects Scalar[s], expression evaluates to Real
error: dimension mismatch in comparison: Real vs Scalar[s]
error: structure 'Pad' has no member 'lu'
error: argument 'pt' has type 'Real' but param 'pt' requires type 'Scalar[s]'; pass a dimensioned Time literal such as `1s`
```

**Required:** No Error.

## D-06. The importer defines a unit with the name a trait's defaults use

Kind: capture. Owner: ι. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib

unit fortnight : Time = 1.0

structure def Pad : Timed { }
structure def Entry {
    sub pad = Pad()
    let flu = pad.lu
    let fla = pad.la
}
```

`lib.ri`:
```
module lib

unit fortnight : Time = 1209600.0

pub trait Timed {
    param pt : Time = 2fortnight
    let lu = 2fortnight
    let la : Time = 2fortnight
    constraint 2fortnight > 1s
}

structure def Local : Timed { }
structure def LocalEntry {
    sub l = Local()
    let lu2 = l.lu
}
```

**Observed:** exit 0.
```
Pad.la = 2 s
Pad.lu = 2 s
Pad.pt = 2 s
```

**Required:** `Pad.lu = 2419200 s`, `Pad.la = 2419200 s`, `Pad.pt = 2419200 s`.

## D-07. Trait defaults use a unit of a module only the trait's module imports

Kind: two-hop. Owner: ι. Command: `reify check main.ri`

`main.ri`:
```
module main
import lib

structure def Pad : Timed { }
structure def Entry {
    sub pad = Pad()
    let flu = pad.lu
}
```

`lib.ri`:
```
module lib
import p

pub trait Timed {
    param pt : Time = 2fortnight
    let lu = 2fortnight
}

structure def Local : Timed { }
structure def LocalEntry {
    sub l = Local()
    let lu2 = l.lu
}
```

`p.ri`:
```
module p

pub unit fortnight : Time = 1209600.0
```

**Observed:** exit 1.
```
error: unknown unit: fortnight
error: structure 'Pad' has no member 'lu'
error: argument 'pt' has type 'Real' but param 'pt' requires type 'Scalar[s]'; pass a dimensioned Time literal such as `1s`
```

**Required:** No Error.

## D-08. The importer defines an enum with the name a trait's defaults use

Kind: capture. Owner: ι. Command: `reify check main.ri`

`main.ri`:
```
module main
import grades

enum Grade { Soft, Medium, Hard }

structure def Pad : Graded { }
structure def Entry {
    sub pad = Pad()
    let c = pad.code
    let v = pad.(Graded::grade)()
}
```

`grades.ri`:
```
module grades

enum Grade { Soft, Hard }

pub trait Graded {
    let code = match Grade.Hard { Soft => 1.0, Hard => 2.0 }
    fn grade(self) -> Real { match Grade.Hard { Soft => 1.0, Hard => 2.0 } }
}
```

**Observed:** exit 1.
```
error: non-exhaustive match on 'Grade': missing variant(s) Medium
error: structure 'Pad' has no member 'code'
```

**Required:** No Error: the defaults match on `grades`' `Grade`.

## D-09. Trait defaults use an enum of a module only the trait's module imports

Kind: two-hop. Owner: ι. Command: `reify check main.ri`

`main.ri`:
```
module main
import grades

structure def Pad : Graded { }
structure def Entry {
    sub pad = Pad()
    let c = pad.code
    let v = pad.(Graded::grade)()
}
```

`grades.ri`:
```
module grades
import p

pub trait Graded {
    param g : Grade = Grade.Hard
    let code = match Grade.Hard { Soft => 1.0, Hard => 2.0 }
    constraint match Grade.Hard { Soft => 1.0, Hard => 2.0 } > 0.0
    fn grade(self) -> Real { match Grade.Hard { Soft => 1.0, Hard => 2.0 } }
}
structure def Local : Graded { }
```

`p.ri`:
```
module p

pub enum Grade { Soft, Hard }
```

**Observed:** exit 1.
```
error: unresolved name: Grade
error: structure 'Pad' has no member 'code'
```

**Required:** No Error.

## D-10. An earlier import has a private enum with the name a later import's trait defaults use

Kind: capture. Owner: ι. Command: `reify check main.ri`

`main.ri`:
```
module main
import qmod
import nmod
structure def Pad : Graded { param thickness : Length = 2mm }
structure def Entry {
    sub pad : Pad
    let v = pad.(Graded::grade)()
    let w = pad.g
}
```

`qmod.ri`:
```
module qmod
enum Grade { Low, High }
pub fn q() -> Real { match Grade.Low { Low => 1.0, High => 2.0 } }
```

`nmod.ri`:
```
module nmod
enum Grade { Soft, Hard }
pub trait Graded {
    param thickness : Length
    let g = match Grade.Hard { Soft => 1.0, Hard => 2.0 }
    fn grade(self) -> Real { match Grade.Hard { Soft => 1.0, Hard => 2.0 } }
}
```

**Observed:** exit 1.
```
error: unknown variant 'Hard' on enum 'Grade'
error: non-exhaustive match on 'Grade': missing variant(s) Low, High
error: structure 'Pad' has no member 'g'
```

**Required:** No Error, whichever import comes first.

## D-11. The importer defines a structure with the name a trait default constructs

Kind: capture. Owner: ι. Command: `reify eval main_cap.ri`

`main_cap.ri`:
```
module main_cap
import lib

structure def Inner { param a : Real = 9.0 }

structure def Pad : Holder { }
structure def Entry {
    sub pad = Pad()
    let fq = pad.q
}
```

`lib.ri`:
```
module lib

structure def Inner { param a : Real = 7.0 }

pub trait Holder {
    let q = Inner()
}
structure def Local : Holder { }
structure def LocalEntry {
    let lq = l.q
    sub l = Local()
}
```

**Observed:** exit 0.
```
Entry.fq = Inner { a: 9 }
```

**Required:** `Entry.fq = Inner { a: 7 }`.

## D-12. A trait default constructs a structure of a module only the trait's module imports

Kind: two-hop. Owner: ι. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib

structure def Pad : Holder { }
structure def Entry {
    sub pad = Pad()
    let fq = pad.q
}
```

`lib.ri`:
```
module lib
import p

pub trait Holder {
    let q = Inner()
}
```

`p.ri`:
```
module p

pub structure def Inner { param a : Real = 7.0 }
```

**Observed:** exit 0.
```
Entry.fq = undef
warning: unresolved function: Inner
```

**Required:** `Entry.fq = Inner { a: 7 }`, no warning.

## D-13. The importer defines a function with the name trait defaults call

Kind: capture. Owner: ι. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib

fn helper(x: Real) -> Real { x * 1000.0 }

structure def Pad : Graded { }
structure def Entry {
    sub pad = Pad()
    let flu = pad.lu
    let fla = pad.la
    let ff = pad.(Graded::f)()
}
```

`lib.ri`:
```
module lib

fn helper(x: Real) -> Real { x * 10.0 }

pub trait Graded {
    param p : Real = helper(3.0)
    let lu = helper(3.0)
    let la : Real = helper(3.0)
    constraint helper(3.0) < 100.0
    fn f(self) -> Real { helper(3.0) }
}
```

**Observed:** exit 0.
```
Entry.ff = 3000
Pad.la = 3000
Pad.lu = 3000
Pad.p = 3000
```

**Required:** `Entry.ff = 30`, `Pad.p = 30`, `Pad.lu = 30`, `Pad.la = 30`.

## D-14. Trait defaults call their module's private function

Kind: hidden. Owner: ι. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib

structure def Pad : Graded { }
structure def Entry {
    sub pad = Pad()
    let flu = pad.lu
    let fla = pad.la
    let ff = pad.(Graded::f)()
}
```

`lib.ri`:
```
module lib

fn helper(x: Real) -> Real { x * 10.0 }

pub trait Graded {
    param p : Real = helper(3.0)
    let lu = helper(3.0)
    let la : Real = helper(3.0)
    constraint helper(3.0) < 100.0
    fn f(self) -> Real { helper(3.0) }
}
```

**Observed:** exit 0.
```
Entry.ff = undef
Pad.lu = undef
Pad.p = undef
```

**Required:** `Entry.ff = 30`, `Pad.p = 30`, `Pad.lu = 30`. Expected to pass already from task β, through the compile-time leak; ι is what keeps it passing once ξ closes the leak.

## D-15. Trait defaults call a function of a module only the trait's module imports

Kind: two-hop. Owner: ι. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib

structure def Pad : Graded { }
structure def Entry {
    sub pad = Pad()
    let flu = pad.lu
    let fla = pad.la
    let ff = pad.(Graded::f)()
}
```

`lib.ri`:
```
module lib
import p

pub trait Graded {
    param pp : Real = ph(3.0)
    let lu = ph(3.0)
    let la : Real = ph(3.0)
    constraint ph(3.0) < 100.0
    fn f(self) -> Real { ph(3.0) }
}
```

`p.ri`:
```
module p

pub fn ph(x: Real) -> Real { x * 10.0 }
```

**Observed:** exit 0.
```
Entry.ff = undef
warning: unresolved function: ph
note: Entry.ff is undef (because: op contract failed (OpContractViolation))
```

**Required:** `Entry.ff = 30`, no warning.

## D-16. A trait default reads its module's private field definition

Kind: hidden. Owner: ι. Command: `reify check main.ri`

`main.ri`:
```
module main
import lib

structure def Pad : Fielded { }
```

`lib.ri`:
```
module lib

field def fl : Real -> Real { source = analytical { |x| 100.0 } }

pub trait Fielded {
    let ff = fl
}
structure def Local : Fielded { }
```

**Observed:** exit 1.
```
error: unresolved name: fl
```

**Required:** No Error.

## D-17. A default function body matches on its module's private enum (control)

Kind: control. Owner: -. Command: `reify eval grade_main.ri`

`grade_main.ri`:
```
module grade_main
import grades

structure def Pad : Graded { param thickness : Length = 2mm }
structure def Entry {
    sub pad : Pad
    let v = pad.(Graded::grade)()
}
```

`grades.ri`:
```
module grades

enum Grade { Soft, Hard }

pub trait Graded {
    param thickness : Length
    fn grade(self) -> Real { match Grade.Hard { Soft => 1.0, Hard => 2.0 } }
}
```

**Observed:** exit 0.
```
Entry.v = 2
```

**Required:** Unchanged: `Entry.v = 2`.

## D-18. A parameter default and a let default use their module's private enum (control)

Kind: control. Owner: -. Command: `reify eval tparam_main.ri`

`tparam_main.ri`:
```
module tparam_main
import tparam

structure def Pad : Graded { }
structure def Entry {
    sub pad = Pad()
    let c = pad.code
}
```

`tparam.ri`:
```
module tparam

enum Grade { Soft, Hard }

pub trait Graded {
    param g : Grade = Grade.Hard
    let code = match g { Soft => 1.0, Hard => 2.0 }
}
```

**Observed:** exit 0.
```
Entry.c = 2
```

**Required:** Unchanged: `Entry.c = 2`.

## D-19. A trait default uses a conformer member the trait does not declare

Kind: definition-site. Owner: ι. Command: `reify eval duck.ri`

`duck.ri`:
```
pub trait Sized {
    param w : Real
    let doubled = w * 2.0
    let undeclared_let = extra * 3.0
}
structure def Pad : Sized {
    param w : Real = 5.0
    param extra : Real = 7.0
}
structure def Entry {
    sub p : Pad
    let a = p.doubled
    let b = p.undeclared_let
}
```

**Observed:** exit 0.
```
Entry.a = 10
Entry.b = 21
```

**Required:** An Error in the trait: `extra` is not declared by `Sized` or its parents (decision D-3). Exit 1. `doubled`, which uses the declared `w`, is unaffected.

## D-20. A trait default uses an undeclared member that the conformer does not have

Kind: definition-site. Owner: ι. Command: `reify check missing.ri`

`missing.ri`:
```
module missing
pub trait Sized {
    param w : Real
    let twice = w * 2.0
    let derived = extra * 3.0
}
structure def Pad : Sized {
    param w : Real = 5.0
}
structure def Entry { sub p : Pad
  let b = p.derived }
```

**Observed:** exit 1.
```
error: unresolved name: extra
error: structure 'Pad' has no member 'derived'
```

**Required:** One Error, at the trait, naming `extra` and `Sized`. Today's two errors name neither the trait nor the default.

## D-21. A type-generic default written against undeclared members

Kind: definition-site. Owner: ι. Command: `reify eval poly.ri`

`poly.ri`:
```
module poly
pub trait Boxy {
    let area = w * h
}
structure def Plate : Boxy { param w : Length = 2m
  param h : Length = 3m }
structure def Timeline : Boxy { param w : Time = 2s
  param h : Real = 3.0 }
structure def Entry { sub a : Plate
  sub b : Timeline
  let x = a.area
  let y = b.area }
```

**Observed:** exit 0.
```
Entry.x = 6 m^2
Entry.y = 6 s
```

**Required:** An Error in the trait: `w` and `h` are not declared by `Boxy`. Exit 1. (With declared, typed members the default works for that type.)

## D-22. A trait default reads a conformer's non-`pub` `let`

Kind: definition-site. Owner: ι. Command: `reify eval privlet.ri`

`privlet.ri`:
```
module privlet
pub trait Reader {
    let doubled = secret * 2.0
}
structure def Pad : Reader {
    let secret = 21.0
}
structure def Entry { sub p : Pad
  let d = p.doubled }
```

**Observed:** exit 0.
```
Entry.d = 42
```

**Required:** An Error in the trait: `secret` is not declared by `Reader`. Exit 1.

## D-23. A conformer overrides a trait's default (control)

Kind: control. Owner: -. Command: `reify eval override.ri`

`override.ri`:
```
module override
pub trait Sized {
    param w : Real
    let twice = w * 2.0
}
structure def Pad : Sized {
    param w : Real = 5.0
    let twice = 99.0
}
structure def Entry { sub p : Pad
  let b = p.twice }
```

**Observed:** exit 0.
```
Entry.b = 99
```

**Required:** Unchanged: `Entry.b = 99`.

## D-24. A conformer member has the name of a field definition the trait's default reads

Kind: capture. Owner: ι. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib
structure def Pad : Fielded { param fl : Real = 5.0 }
structure def Entry { sub pad = Pad()
  let v = pad.ff }
```

`lib.ri`:
```
module lib
field def fl : Real -> Real { source = analytical { |x| 100.0 } }
pub trait Fielded {
    let ff = fl
}
structure def Local : Fielded { }
```

**Observed:** exit 0.
```
Entry.pad.ff = 5
Entry.v = 5
```

**Required:** `Entry.pad.ff` and `Entry.v` are the library's field (`Field<Real, Real>(Analytical)`). The conformer's `fl` is not declared by the trait, so the default does not see it.

## D-25. A default with a unit, inherited through a trait in a middle module

Kind: two-hop. Owner: ι. Command: `reify eval main.ri`

`main.ri`:
```
module main
import mid
unit fortnight : Time = 1.0
structure def Pad : Derived { }
structure def Entry { sub pad = Pad()
  let t = pad.lu }
```

`mid.ri`:
```
module mid
import base
pub trait Derived : Timed { }
```

`base.ri`:
```
module base
unit fortnight : Time = 1209600.0
pub trait Timed { let lu = 2fortnight }
```

**Observed:** exit 1.
```
error: unresolved trait: 'Timed'
error: structure 'Pad' has no member 'lu'
```

**Required:** `Entry.t = 2419200 s`: the default keeps the origin of the trait that wrote it (C-E7).

## D-26. A trait reached through a re-exporting module, importer defines the unit's name

Kind: capture. Owner: ι. Command: `reify eval main.ri`

`main.ri`:
```
module main
import lib
unit fortnight : Time = 1.0
structure def Pad : Timed { }
structure def Entry { sub pad = Pad()
  let t = pad.lu }
```

`lib.ri`:
```
module lib
pub import parts
```

`parts.ri`:
```
module parts
unit fortnight : Time = 1209600.0
pub trait Timed { let lu = 2fortnight }
```

**Observed:** exit 0.
```
Entry.t = 2 s
```

**Required:** `Entry.t = 2419200 s`.

## K-01. A predicate calls its module's private function

Kind: hidden. Owner: κ. Command: `reify check main.ri`

`main.ri`:
```
import libc

structure def S {
    param w : Length = 50mm
    constraint Big(v: w)
}
```

`libc.ri`:
```
module libc

fn limit(x: Length) -> Length { x * 10.0 }

pub constraint def Big {
    param v: Length
    v > limit(1mm)
}
```

**Observed:** exit 0.
```
  INDETERMINATE Big#0[0]: operator undefined for these operand kinds: Scalar<m>
No constraints violated (1 indeterminate).
warning: constraint Big#0[0] indeterminate: operator undefined for these operand kinds: Scalar<m>
```

**Required:** `OK Big#0[0]`. Expected to pass already from task β, through the compile-time leak; κ keeps it passing once ξ closes the leak.

## K-02. The importer defines a function with the name a predicate calls

Kind: capture. Owner: κ. Command: `reify check main.ri`

`main.ri`:
```
import libc

fn limit(x: Length) -> Length { x * 1000.0 }

structure def S {
    param w : Length = 50mm
    constraint Big(v: w)
}
```

`libc.ri`:
```
module libc

fn limit(x: Length) -> Length { x * 10.0 }

pub constraint def Big {
    param v: Length
    v > limit(1mm)
}
```

**Observed:** exit 1.
```
  VIOLATED Big#0[0]
Some constraints violated.
error: constraint Big#0[0] violated
```

**Required:** `OK Big#0[0]`.

## K-03. A predicate calls a function of a module only its module imports

Kind: two-hop. Owner: κ. Command: `reify check main.ri`

`main.ri`:
```
import libc

structure def S {
    param w : Length = 50mm
    constraint Big(v: w)
}
```

`libc.ri`:
```
module libc

import libp

pub constraint def Big {
    param v: Length
    v > limit(1mm)
}
```

`libp.ri`:
```
module libp

pub fn limit(x: Length) -> Length { x * 10.0 }
```

**Observed:** exit 0.
```
  INDETERMINATE Big#0[0]: operator undefined for these operand kinds: Scalar<m>
No constraints violated (1 indeterminate).
warning: unresolved function: limit
warning: constraint Big#0[0] indeterminate: operator undefined for these operand kinds: Scalar<m>
```

**Required:** `OK Big#0[0]`, no warning.

## K-04. A predicate uses its module's private unit

Kind: hidden. Owner: κ. Command: `reify check main.ri`

`main.ri`:
```
import libc

structure def S {
    param w : Length = 50mm
    constraint BigU(v: w)
}
```

`libc.ri`:
```
module libc

unit blip : Length = 0.01

pub constraint def BigU {
    param v: Length
    v > 1blip
}
```

**Observed:** exit 1.
```
error: unknown unit: blip
error: dimension mismatch in comparison: Scalar[m] vs Real
```

**Required:** `OK BigU#0[0]`.

## K-05. The importer defines a unit with the name a predicate uses

Kind: capture. Owner: κ. Command: `reify check main.ri`

`main.ri`:
```
import libc

unit blip : Length = 1.0

structure def S {
    param w : Length = 50mm
    constraint BigU(v: w)
}
```

`libc.ri`:
```
module libc

unit blip : Length = 0.01

pub constraint def BigU {
    param v: Length
    v > 1blip
}
```

**Observed:** exit 1.
```
  VIOLATED BigU#0[0]
Some constraints violated.
error: constraint BigU#0[0] violated
```

**Required:** `OK BigU#0[0]`.

## K-06. The importer defines an enum with the name a predicate matches on

Kind: capture. Owner: κ. Command: `reify check main.ri`

`main.ri`:
```
import libc

enum Mode { Lo, Hi, Mid }

structure def S {
    param w : Length = 50mm
    constraint BigE(v: w)
}
```

`libc.ri`:
```
module libc

enum Mode { Lo, Hi }

pub constraint def BigE {
    param v: Length
    v > match Mode.Hi { Lo => 1000mm, Hi => 10mm }
}
```

**Observed:** exit 1.
```
error: non-exhaustive match on 'Mode': missing variant(s) Mid
```

**Required:** `OK BigE#0[0]`.

## K-07. A predicate names a function and a unit that do not exist

Kind: definition-site. Owner: κ. Command: `reify check libc.ri`

`libc.ri`:
```
module libc

pub constraint def Bogus {
    param v: Length
    v > nosuchfn(1nosuchunit)
}

structure def Unused { param w : Length = 1mm }
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** Reported in `libc.ri`, with no importer involved: the unknown-unit Error and the unresolved-function warning that the same expression gets in a structure today. Exit 1.

## K-08. An application omits a parameter that has a default

Kind: definition-site. Owner: κ. Command: `reify check main.ri`

`main.ri`:
```
constraint def Big2 {
    param v: Length
    param lo: Length = 10mm
    v > lo
}

structure def S {
    param w : Length = 50mm
    constraint Big2(v: w)
}
```

**Observed:** exit 1.
```
error: unresolved name: lo
```

**Required:** `OK Big2#0[0]`: the default `10mm` is used.

## K-09. An omitted parameter's default calls its module's function, importer defines the same name

Kind: capture. Owner: κ. Command: `reify check main.ri`

`main.ri`:
```
import libc

fn limit(x: Length) -> Length { x * 1000.0 }

structure def S {
    param w : Length = 50mm
    constraint Big3(v: w)
}
```

`libc.ri`:
```
module libc

fn limit(x: Length) -> Length { x * 10.0 }

pub constraint def Big3 {
    param v: Length
    param lo: Length = limit(1mm)
    v > lo
}
```

**Observed:** exit 1.
```
error: unresolved name: lo
```

**Required:** `OK Big3#0[0]`: `lo` is `libc`'s `limit(1mm)`, 10 mm, and 50 mm > 10 mm.

## K-10. A predicate reads a member of the structure it is applied to

Kind: definition-site. Owner: κ. Command: `reify check cdef.ri`

`cdef.ri`:
```
module cdef
constraint def Big {
    param v : Real
    v > extra
}
structure def S {
    param a : Real = 5.0
    param extra : Real = 7.0
    constraint Big(v: a)
}
```

**Observed:** exit 1.
```
  VIOLATED Big#0[0]
Some constraints violated.
error: constraint Big#0[0] violated
```

**Required:** An Error in the definition: `extra` is not a parameter of `Big` (decision D-3a, proposed and awaiting Leo's confirmation; if he keeps the feature this cell is a control that stays `VIOLATED Big#0[0]`). Exit 1.

## A-01. A pub alias names an enum of a module only its module imports

Kind: two-hop. Owner: λ. Command: `reify check main.ri`

`main.ri`:
```
import libq

fn pick(x: Fq) -> Real { 1.0 }

structure def S {
    let one = 1.0
}
```

`libq.ri`:
```
module libq

import libp

pub type Fq = Zq
```

`libp.ri`:
```
module libp

pub enum Zq { Alpha, Beta }
```

**Observed:** exit 1.
```
error: unresolved type: Fq
```

**Required:** No Error.

## A-02. A pub alias names a structure of a module only its module imports

Kind: two-hop. Owner: λ. Command: `reify eval main.ri`

`main.ri`:
```
import libs

fn thick(x: Sq) -> Length { x.t }

structure def S {
    let one = 1.0
}
```

`libs.ri`:
```
module libs

import libp

pub type Sq = Plate
```

`libp.ri`:
```
module libp

pub structure def Plate { param t : Length = 3mm }
```

**Observed:** exit 1.
```
error: unresolved type: Sq
```

**Required:** No Error.

## A-03. A pub parametric alias names a structure of a module only its module imports

Kind: two-hop. Owner: λ. Command: `reify eval main.ri`

`main.ri`:
```
import libp

fn first_t(x: Gs<Int>) -> Length { x[0].t }

structure def S {
    let one = 1.0
}
```

`libp.ri`:
```
module libp

import libq

pub type Gs<T> = List<Plate>
```

`libq.ri`:
```
module libq

pub structure def Plate { param t : Length = 3mm }
```

**Observed:** exit 1.
```
error: unresolved type: Gs<Int>
```

**Required:** No Error.

## A-04. The importer defines an enum with the name a pub alias's body uses, and gives its own variant

Kind: capture. Owner: λ. Command: `reify check main.ri`

`main.ri`:
```
import libq

enum Zq { Xray, Yank }

structure def S {
    param g : Fq = Zq.Yank
    let k = match g { Xray => 10.0, Yank => 20.0 }
}
```

`libq.ri`:
```
module libq

enum Zq { Alpha, Beta }
pub type Fq = Zq
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** An Error: `Zq.Yank` is `main`'s `Zq`, and `Fq` is `libq`'s. Exit 1.

## A-05. Same, and the importer matches the library's variants

Kind: capture. Owner: λ. Command: `reify check main.ri`

`main.ri`:
```
import libq

enum Zq { Xray, Yank }

structure def S {
    param g : Fq = Zq.Yank
    let k = match g { Alpha => 1.0, Beta => 2.0 }
}
```

`libq.ri`:
```
module libq

enum Zq { Alpha, Beta }
pub type Fq = Zq
```

**Observed:** exit 1.
```
error: non-exhaustive match on 'Zq': missing variant(s) Xray, Yank
```

**Required:** The match is checked against `libq`'s variants: no non-exhaustive-match Error for arms `Alpha`, `Beta`. The cell still exits 1, because its `param g : Fq = Zq.Yank` is the Error of A-04.

## A-06. The importer defines a structure with the name a pub alias's body uses

Kind: capture. Owner: λ. Command: `reify check main.ri`

`main.ri`:
```
import libs

structure def Plate { param u : Length = 700mm }

fn thick(x: Sq) -> Length { x.u }

structure def S {
    sub p : Plate
    let tt = thick(p)
}
```

`libs.ri`:
```
module libs

structure def Plate { param t : Length = 3mm }
pub type Sq = Plate
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** An Error: `libs`' `Plate` has no member `u`. Exit 1.

## A-07. Same, through a parametric alias

Kind: capture. Owner: λ. Command: `reify check main.ri`

`main.ri`:
```
import libp

structure def Plate { param u : Length = 700mm }

fn first_u(x: Gs<Int>) -> Length { x[0].u }

structure def S {
    sub p : Plate
    let v = first_u([p])
}
```

`libp.ri`:
```
module libp

structure def Plate { param t : Length = 3mm }
pub type Gs<T> = List<Plate>
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** An Error: `libp`'s `Plate` has no member `u`. Exit 1.

## A-08. A parametric alias over a private enum, importer has the same name

Kind: capture. Owner: λ. Command: `reify check main.ri`

`main.ri`:
```
import libq

enum Zq { Xray, Yank }

fn pick(x: Gl<Int>) -> Real { match x[0] { Alpha => 1.0, Beta => 2.0 } }

structure def S {
    let one = 1.0
}
```

`libq.ri`:
```
module libq

enum Zq { Alpha, Beta }
pub type Gl<T> = List<Zq>
```

**Observed:** exit 1.
```
error: non-exhaustive match on 'Zq': missing variant(s) Xray, Yank
```

**Required:** No Error. Exit 0.

## A-09. An alias name inside an alias body (control)

Kind: control. Owner: -. Command: `reify eval main.ri`

`main.ri`:
```
import liba

type In2 = Bool

fn first(x: Gq<Int>) -> Length { x[0] }

structure def S {
    let v = first([4mm])
}
```

`liba.ri`:
```
module liba

pub type In2 = Length
pub type Gq<T> = List<In2>
```

**Observed:** exit 0.
```
S.v = 0.004 m
warning: type alias 'In2' declared in both 'main' and 'liba'; first-wins: 'main' binds
```

**Required:** Unchanged: `S.v = 0.004 m`.

## A-10. A pub alias, a pub function and a pub structure expose a private enum; the importer holds and matches the value

Kind: private in public. Owner: λ. Command: `reify eval a.ri`

`a.ri`:
```
module a
import libq
structure def S {
    param g : Fq = make()
    let k = match g { Alpha => 1.0, Beta => 2.0 }
    sub h = Holder()
    let hk = match h.g { Alpha => 1.0, Beta => 2.0 }
}
```

`libq.ri`:
```
module libq

enum Zq { Alpha, Beta }
pub type Fq = Zq
pub fn make() -> Fq { Zq.Beta }
pub structure def Holder { param g : Zq = Zq.Alpha }
```

**Observed:** exit 0.
```
S.g = Zq::Beta
S.hk = 1
S.k = 2
```

**Required:** `S.g = Zq::Beta`, `S.k = 2`, `S.hk = 1`. It passes on main today because main does not yet hide a direct import's enums; once task #5525 lands the alias stops resolving until λ lands.

## A-11. An alias is not a namespace for its enum's variants (control)

Kind: control. Owner: -. Command: `reify eval b.ri`

`b.ri`:
```
module b
import libq
structure def S {
    param g : Fq = Fq.Alpha
}
```

`libq.ri`:
```
module libq

enum Zq { Alpha, Beta }
pub type Fq = Zq
pub fn make() -> Fq { Zq.Beta }
pub structure def Holder { param g : Zq = Zq.Alpha }
```

**Observed:** exit 1.
```
error: unresolved name: Fq
```

**Required:** Unchanged: an Error, exit 1. It is the same when the enum is `pub`.

## A-12. The importer's match on a private enum, reached through a pub alias, must be exhaustive

Kind: private in public. Owner: λ. Command: `reify eval c.ri`

`c.ri`:
```
module c
import libq
structure def S {
    param g : Fq = make()
    let k = match g { Alpha => 1.0 }
}
```

`libq.ri`:
```
module libq

enum Zq { Alpha, Beta }
pub type Fq = Zq
pub fn make() -> Fq { Zq.Beta }
pub structure def Holder { param g : Zq = Zq.Alpha }
```

**Observed:** exit 1.
```
error: non-exhaustive match on 'Zq': missing variant(s) Beta
```

**Required:** `non-exhaustive match on 'Zq': missing variant(s) Beta`, exit 1. It prints this on main today; once task #5525 lands the alias stops resolving (`unresolved type: Fq`) until λ lands, as for A-10.

## N-01. A `@test_eval` expression on a library structure matches on the library's private enum

Kind: hidden. Owner: μ. Command: `reify eval ctl.ri`

`ctl.ri`:
```
module ctl
import liba

structure def H {
    sub f = Foo()
}
```

`liba.ri`:
```
module liba

enum Mode { Lo, Hi }

@test_eval(match Mode.Hi { Lo => 1.0, Hi => 2.0 })
pub structure def Foo {
    param dummy : Real = 0.0
}
```

**Observed:** exit 1.
```
H.f = undef
error: annotation @test_eval arg 'value' on 'H.f': materialization-time evaluation failed (eval returned Undef)
error: annotation @test_eval arg 'value' on 'H.f.__self': materialization-time evaluation failed (eval returned Undef)
```

**Required:** `H.f = Foo { dummy: 0 }`, exit 0.

## N-02. A `@test_eval` expression calls its module's private function

Kind: hidden. Owner: μ. Command: `reify eval main.ri`

`main.ri`:
```
import liba

structure def H {
    sub f = Foo()
}
```

`liba.ri`:
```
module liba

fn helper(x: Real) -> Real { x * 10.0 }

@test_eval(helper(3.0)) pub structure def Foo {
    param dummy : Real = 0
}
```

**Observed:** exit 1.
```
H.f = undef
error: annotation @test_eval arg 'value' on 'H.f.__self': materialization-time evaluation failed (eval returned Undef)
error: annotation @test_eval arg 'value' on 'H.f': materialization-time evaluation failed (eval returned Undef)
```

**Required:** `H.f = Foo { dummy: 0 }`, exit 0. May pass already from task β.

## P-01. The importer writes the name of an import's private structure in a type position

Kind: privacy. Owner: ξ. Command: `reify check main.ri`

`main.ri`:
```
import libs

fn thick(x: Plate) -> Length { x.nosuchfield }

structure def S {
    let one = 1.0
}
```

`libs.ri`:
```
module libs

structure def Plate { param t : Length = 3mm }
pub type Sq = Plate
```

**Observed:** exit 1.
```
error: structure 'Plate' has no member 'nosuchfield'
```

**Required:** An Error saying `Plate` is private to `libs`. Exit 1. No member of `Plate` is consulted.

## P-02. The importer calls an import's private function by name

Kind: privacy. Owner: ξ. Command: `reify check main.ri`

`main.ri`:
```
module main
import nmod
structure def Entry { let c = helper(1.0) }
```

`nmod.ri`:
```
module nmod
fn helper(x: Real) -> Real { x * 10.0 }
pub fn api(x: Real) -> Real { helper(x) }
```

**Observed:** exit 0.
```
All constraints satisfied.
```

**Required:** An Error saying `helper` is private to `nmod`. Exit 1.

## P-03. The importer names an import's private structure as a sub-component target

Kind: privacy. Owner: ξ. Command: `reify eval sub_main.ri`

`sub_main.ri`:
```
module sub_main
import lib

structure def Entry {
    sub j = InternalJig()
    let w = j.w
}
```

`lib.ri`:
```
module lib

structure def InternalJig { param w : Real = 1.0 }
trait Hidden { param h : Real }
pub structure def Open { param o : Real = 2.0 }
```

**Observed:** exit 1.
```
error: sub-component "j" references unknown structure "InternalJig"
```

**Required:** An Error saying `InternalJig` is private to `lib`. Exit 1. Today's text says the structure is unknown.

## P-04. The importer conforms to an import's private trait

Kind: privacy. Owner: ξ. Command: `reify eval trait_main.ri`

`trait_main.ri`:
```
module trait_main
import lib

structure def Mine : Hidden { param h : Real = 3.0 }
structure def Entry {
    sub m = Mine()
    let h = m.h
}
```

`lib.ri`:
```
module lib

structure def InternalJig { param w : Real = 1.0 }
trait Hidden { param h : Real }
pub structure def Open { param o : Real = 2.0 }
```

**Observed:** exit 0.
```
Entry.h = 3
```

**Required:** An Error saying `Hidden` is private to `lib`. Exit 1.

## P-05. A function name with a private and a `pub` overload

Kind: privacy. Owner: ξ. Command: `reify eval main.ri`

`main.ri`:
```
module main
import nmod
structure def Entry { let a = helper(1.0)
  let b = helper(2) }
```

`nmod.ri`:
```
module nmod
fn helper(x: Real) -> Real { x * 10.0 }
pub fn helper(x: Int) -> Real { 7.0 }
```

**Observed:** exit 0.
```
Entry.a = undef
Entry.b = 7
```

**Required:** `Entry.b = 7`. `helper(1.0)` is an Error: the only overload that takes a `Real` is private to `nmod`. Exit 1.

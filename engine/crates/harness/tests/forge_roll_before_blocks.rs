//! D-2392. A result table that matters both before and during combat.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    rng::GameRng, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SPELL: &str = "Test Battle Plans";
const ROLL:&str="Name:Test Battle Plans
ManaCost:0
Types:Instant
A:SP$ RollDice | ActivationPhases$ Upkeep->Declare Attackers | Amount$ 2 | Sides$ 20 | IgnoreLower$ 1 | ResultSubAbilities$ 1-14:Pick,15-20:Assign | SpellDescription$ Text.
SVar:Pick:DB$ ChooseCard | Choices$ Creature | Amount$ N | MinAmount$ 0 | ChoiceTitle$ Select creatures | SubAbility$ Mark
SVar:Mark:DB$ Effect | StaticAbilities$ Require
SVar:Require:Mode$ MustBlock | ValidCreature$ Card.ChosenCardStrict | Description$ Text.
SVar:N:Count$Valid Creature
SVar:Assign:DB$ Effect | StaticAbilities$ Direct
SVar:Direct:Mode$ Continuous | Affected$ Player | DeclaresBlockers$ You | Description$ Text.
Oracle:Cast this spell only before combat or during combat before blockers are declared.";
const ELF: &str =
    "Name:Test Field Warden\nManaCost:1\nTypes:Creature Elf\nPT:1/2\nK:Shroud\nOracle:Shroud";
const BIRD: &str =
    "Name:Test Field Lark\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Flying\nOracle:Flying";
const EXTRA: &str = "Name:Test March Bell\nManaCost:1\nTypes:Artifact\n\
A:AB$ UntapAll | Cost$ 1 | ValidCards$ Creature.attacking | ActivationPhases$ BeginCombat->EndCombat | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat\nOracle:Text.";
const GUIDE: &str = "Name:Test Lucky Crown\nManaCost:2\nTypes:Artifact\n\
R:Event$ RollDice | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ Number | VarValue$ ReplaceCount$Number/Plus.1 | SubAbility$ Less\n\
SVar:Less:DB$ ReplaceEffect | VarName$ Ignore | VarValue$ ReplaceCount$Ignore/Plus.1\nOracle:Text.";
const WATCH: &str = "Name:Test Lucky Star\nManaCost:2\nTypes:Artifact\n\
T:Mode$ RolledDie | ValidPlayer$ You | ValidResult$ GE1 | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";

fn scene(step: Step, caster: PlayerId, rolls: impl Fn([u64; 3]) -> bool) -> Scenario {
    let seed = (0..1000)
        .find(|&i| {
            let mut rng = GameRng::from_seed_u64(i);
            rolls(std::array::from_fn(|_| rng.below(20) + 1))
        })
        .unwrap();
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ROLL, ELF, BIRD, EXTRA, GUIDE, WATCH], &[]),
        seed,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.card(caster, Hand, SPELL);
    sc
}

fn attack(s: &mut Script, attacker: ObjectId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
}
fn can_cast(s: &Script) -> bool {
    s.has(|g, o| matches!(o,OptionDesc::CastSpell{card} if g.name(*card)==SPELL))
}
fn check_retained(s: &Script, value: u32, ignored: usize) {
    assert_eq!(
        s.count(|e| matches!(e,Event::DiceRolled{sides:20,natural,..} if natural==&[value])),
        1
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::DieIgnored{face,..} if *face<=value)),
        ignored
    );
}

#[test]
fn pick_any_number_without_targeting_and_only_legal_blocks_are_required() {
    let mut sc = scene(Step::BeginningOfCombat, A, |[a, b, _]| {
        a != b && a.max(b) == 14
    });
    let attacker = sc.card(A, Battlefield, "Test Field Warden");
    let blocker = sc.card(B, Battlefield, "Test Field Warden");
    let tapped = sc.card(B, Battlefield, "Test Field Warden");
    sc.tapped(tapped);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
    assert!(
        text.contains("ignore the lower roll")
            && text.contains("any number of creatures")
            && text.contains("each chosen creature blocks")
            && text.contains("before blockers"),
        "{text}"
    );
    s.cast(SPELL).pay().pass_all();
    check_retained(&s, 14, 1);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 3);
    assert!(matches!(
        s.decision().prim,
        Primitive::PickN { min: 0, max: 3 }
    ));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for (g, choices) in [(&mut s, vec![blocker, tapped]), (&mut saved, vec![])] {
        let selected = choices
            .iter()
            .map(|&card| {
                g.options()
                    .iter()
                    .position(|o| *o == OptionDesc::Card { card })
                    .unwrap()
            })
            .collect();
        g.respond(Response::Pick(selected)).pass_all();
        attack(g, attacker);
        g.pass_all();
        assert_eq!((g.who(), g.kind()), (B, ChoiceKind::DeclareBlockers));
        assert_eq!(g.options(), [OptionDesc::Block { blocker, attacker }]);
        assert!(
            matches!(g.decision().prim,Primitive::PickN{min,max:1} if min==usize::from(!choices.is_empty()))
        );
        g.respond(Response::Pick(if choices.is_empty() {
            vec![]
        } else {
            vec![0]
        }));
    }
}

#[test]
fn a_third_player_can_choose_legal_blocks_after_attacks() {
    let mut sc = scene(Step::BeginningOfCombat, C, |[a, b, _]| {
        a != b && a.max(b) == 15
    });
    let elf = sc.card(A, Battlefield, "Test Field Warden");
    let bird = sc.card(A, Battlefield, "Test Field Lark");
    let blocker = sc.card(B, Battlefield, "Test Field Warden");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, elf);
    attack(&mut s, bird);
    s.pass().pass().cast(SPELL).pay().pass_all();
    check_retained(&s, 15, 1);
    s.pass_all();
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::DeclareBlockers));
    assert_eq!(
        s.options(),
        [OptionDesc::Block {
            blocker,
            attacker: elf
        }]
    );
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 1);
}

#[test]
fn tie_after_an_extra_die_preserves_only_one_die_for_triggers() {
    let mut sc = scene(Step::Upkeep, A, |[a, b, c]| a == b && c < a);
    sc.cards(A, Battlefield, &["Test Lucky Crown", "Test Lucky Star"]);
    let mut s = Script::new(sc.build());
    s.cast(SPELL).pay().pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::IgnoreLowest));
    let [
        OptionDesc::IgnoreDie { position: 1, face },
        OptionDesc::IgnoreDie { position: 2, .. },
    ] = s.options()
    else {
        panic!()
    };
    let face = *face;
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![1]));
        assert_eq!(
            g.count(|e| matches!(e, Event::DieIgnored { position: 2, .. })),
            1
        );
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 41);
    }
    check_retained(&s, face, 2);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn the_during_combat_window_reopens_in_an_extra_combat() {
    let mut sc = scene(Step::PrecombatMain, A, |_| true);
    sc.cards(A, Battlefield, &["Test March Bell", "Forest"]);
    let mut s = Script::new(sc.build());
    assert!(can_cast(&s));
    s.pass_all()
        .activate("Test March Bell")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareAttackers);
    assert!(can_cast(&s));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    assert!(!can_cast(&s));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    assert!(can_cast(&s));
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    assert!(!can_cast(&s));
}

#[test]
fn reject_inconsistent_ignored_dice_turn_windows_and_local_choices() {
    for bad in [
        ROLL.replace("IgnoreLower$ 1", "IgnoreLower$ 2"),
        ROLL.replace("Amount$ 2", "Amount$ 3"),
        ROLL.replace("15-20", "16-20"),
        ROLL.replace("before combat or during combat ", ""),
        ROLL.replace(
            "Upkeep->Declare Attackers",
            "Upkeep->Declare Attackers | ActivationFirstCombat$ True",
        ),
        ROLL.replace("MinAmount$ 0", "MinAmount$ 1"),
        ROLL.replace("Count$Valid Creature", "Count$Valid Creature.YouCtrl"),
        ROLL.replace("Card.ChosenCardStrict", "Card.ChosenCard"),
        ROLL.replace(
            "StaticAbilities$ Require",
            "StaticAbilities$ Require | Duration$ UntilEndOfCombat",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

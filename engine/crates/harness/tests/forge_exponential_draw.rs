//! D-1405. See docs/rules-notes/d1405-exponential-draw.md.
use card_model::{ManaType, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    client::{EventView, HIDDEN, Seat},
    events::DrawCount,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Bifurcation";
const SPELL: &str = "Name:Test Bifurcation
ManaCost:X X U
Types:Sorcery
A:SP$ Draw | ValidTgts$ Player | NumCards$ N | SpellDescription$ Text.
SVar:X:Count$xPaid
SVar:N:Number$2/Pow.X
Oracle:Text.";
const COPY: &str = "Name:Test Twin Note\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy it. You may choose new targets for the copy.";
const WIN: &str = "Name:Test Blind Study\nManaCost:1\nTypes:Artifact\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | IsPresent$ Card.YouOwn | PresentZone$ Library | PresentCompare$ EQ0 | ReplaceWith$ End | Description$ Text.\nSVar:End:DB$ WinsGame | Defined$ You\nOracle:Text.";
const DOUBLE: &str = "Name:Test Review Board\nManaCost:2\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";
const LIMIT: &str = "Name:Test Reading Rule\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
const SHELF: &str = "Name:Test Half Share\nManaCost:2\nTypes:Artifact\nR:Event$ DrawCards | ActiveZones$ Battlefield | ValidPlayer$ Player.Opponent | Number$ GE2 | ReplaceWith$ Share | Description$ Text.\nSVar:Share:DB$ Draw | Defined$ You & ReplacedPlayer\nOracle:Text.";
fn scene(x: u32, library: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, COPY, WIN, DOUBLE, LIMIT, SHELF, BONUS], &[]),
        1405,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Island", 12);
    sc.library(B, "Forest", library);
    sc.cards(A, Hand, &[NAME, "Test Twin Note"]);
    sc.st.players[A.index()]
        .mana_pool
        .add(ManaType::Blue, 2 * x + 1);
    sc
}
fn cast(sc: Scenario, x: u32) -> Script {
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(text.contains("2^X"), "{text}");
    s.cast(NAME).x(x).target_player(B).pay();
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    s
}
#[test]
fn cr_107_3a_one_at_zero_copies_use_the_same_exponent() {
    for x in 0..=3 {
        let mut s = cast(scene(x, 12), x);
        s.cast("Test Twin Note")
            .target(NAME)
            .pass_all()
            .target_player(A)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 1 << x);
        assert_eq!(s.st.player(B).drawn_this_turn, 1 << x);
    }
}
#[test]
fn cr_121_4_very_large_exponents_retain_the_exact_remainder_and_private_draws() {
    for x in [20, 31, 32, 40, 70] {
        let mut s = cast(scene(x, 3), x);
        let mut spectator = EventView::new(&s.st, Seat::Spectator);
        let mark = s.events.len();
        s.pass_all();
        assert_eq!(s.st.player(B).drawn_this_turn, 3);
        assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
        let visible = spectator.redact(&s.events[mark..]);
        assert!(
            visible
                .iter()
                .all(|e| !matches!(e,Event::Drew{card,..} if *card!=HIDDEN))
        );
        let remaining = if x <= 32 {
            DrawCount::Fixed(((1u64 << x) - 4) as u32)
        } else {
            DrawCount::TwoToPower {
                exponent: x,
                completed: 4,
            }
        };
        assert!(visible.contains(&Event::RepeatedDrawEvents {
            previous: 1,
            repetitions: remaining
        }));
        assert_eq!(
            s.count(|e| matches!(e, Event::DrewFromEmptyLibrary { player: B })),
            1
        );
    }
}
#[test]
fn cr_121_6a_an_empty_library_can_win_before_the_next_draw() {
    let mut sc = scene(40, 2);
    sc.card(B, Battlefield, "Test Blind Study");
    let mut s = cast(sc, 40);
    s.pass_all();
    assert_eq!(s.st.player(B).drawn_this_turn, 2);
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(B));
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::RepeatedDrawEvents { .. } | Event::DrewFromEmptyLibrary { .. }
        )),
        0
    );
}
#[test]
fn cr_121_2a_group_replacements_and_individual_limits_precede_empty_draws() {
    for group in [false, true] {
        let mut sc = scene(40, 2);
        sc.card(
            A,
            Battlefield,
            if group {
                "Test Half Share"
            } else {
                "Test Reading Rule"
            },
        );
        let mut s = cast(sc, 40);
        s.pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, u32::from(group));
        assert_eq!(s.st.player(B).drawn_this_turn, 1);
        assert!(s.st.result.is_none());
    }
}
#[test]
fn cr_121_6b_only_an_unchanging_complete_branch_can_repeat() {
    let mut sc = scene(40, 3);
    sc.card(B, Battlefield, "Test Review Board");
    let mut s = cast(sc, 40);
    s.pass_all();
    assert_eq!(s.st.player(B).drawn_this_turn, 3);
    assert!(s.events.contains(&Event::RepeatedDrawEvents {
        previous: 3,
        repetitions: DrawCount::TwoToPower {
            exponent: 40,
            completed: 3
        }
    }));
}
#[test]
fn cr_616_1_no_shortcut_across_replacement_decisions() {
    let mut sc = scene(40, 0);
    let win = sc.card(B, Battlefield, "Test Blind Study");
    sc.card(B, Battlefield, "Test Review Board");
    let mut s = cast(sc, 40);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick(
            "win",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==win),
        );
        assert_eq!(g.st.result.as_ref().unwrap().winner, Some(B));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn other_powers_missing_x_and_optional_draws_remain_blocked() {
    for bad in [
        SPELL.replace("2/Pow", "3/Pow"),
        SPELL.replace("Count$xPaid", "Count$YourLifeTotal"),
        SPELL.replace("X X U", "U"),
        SPELL.replace("NumCards$ N", "NumCards$ N | Upto$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const BONUS: &str = "Name:Test Pocket Notebook\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
R:Event$ DrawCards | ActiveZones$ Battlefield | ValidPlayer$ You | CheckSVar$ Size | SVarCompare$ LE1 | ReplaceWith$ Extra | Description$ Text.\n\
SVar:Extra:DB$ Draw | NumCards$ ReplaceCount$Number/Plus.1\nSVar:Size:Count$ValidHand Card.YouOwn\nOracle:Text.";

#[test]
fn extra_draw_is_exact_even_when_the_original_count_exceeds_u32() {
    for x in [32, 60, 100] {
        let mut sc = scene(x, 3);
        sc.card(B, Battlefield, "Test Pocket Notebook");
        let mut s = cast(sc, x);
        s.pass_all();
        let repetitions = if x == 32 {
            DrawCount::Fixed(u32::MAX - 2)
        } else {
            DrawCount::TwoToPower {
                exponent: x,
                completed: 3,
            }
        };
        assert_eq!(s.st.player(B).drawn_this_turn, 3);
        assert!(s.events.contains(&Event::RepeatedDrawEvents {
            previous: 1,
            repetitions
        }));
        assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
    }
}

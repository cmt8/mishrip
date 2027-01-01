//! D-2366. See docs/rules-notes/d2366-additional-spell-limit.md.
use card_model::{ManaType, PlayerRule, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Scar Ritual";
const RITUAL: &str = "Name:Test Scar Ritual\nManaCost:1 R R R\nTypes:Sorcery\n\
A:SP$ Mana | Produced$ R | Amount$ 7 | SubAbility$ Limit | SpellDescription$ Text.\n\
SVar:Limit:DB$ Effect | StaticAbilities$ Ban | Triggers$ Count\n\
SVar:Ban:Mode$ CantBeCast | Caster$ You | CheckSVar$ Total | Description$ Text.\n\
SVar:Total:Remembered$Amount\n\
SVar:Count:Mode$ SpellCast | ValidActivatingPlayer$ You | Static$ True | Secondary$ True | Execute$ Track\n\
SVar:Track:DB$ Pump | RememberObjects$ TriggeredCard\nOracle:Text.";
const QUICK: &str = "Name:Test Scar Flash\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LAW: &str = "Name:Test Scar Edict\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantBeCast | ValidCard$ Card | Caster$ Player | NumLimitEachTurn$ 1 | Description$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Scar Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const USE: &str = "Name:Test Scar Flask\nManaCost:2\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Scar Pages\nManaCost:1\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SubAbility$ Now | SpellDescription$ Text.\n\
SVar:Now:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Draw a card. You may cast a spell with mana value 2 or less from your hand without paying its mana cost.";
fn setup(ritual: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ritual, QUICK, LAW, DENY, USE, FREE], &[]),
        2366,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Mountain"; 4]);
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Scar Flash",
            "Test Scar Flash",
            "Test Scar Flash",
        ],
    );
    sc.cards(B, Hand, &["Test Scar Flash", "Test Scar Silence"]);
    sc
}
fn remaining(s: &Script) -> Vec<u32> {
    player_view(&s.st, B).players[0]
        .rules
        .iter()
        .filter_map(|r| match r {
            PlayerRule::AdditionalSpellLimit(n) => Some(*n),
            _ => None,
        })
        .collect()
}
#[test]
fn count_only_later_casts_even_when_the_last_spell_is_countered() {
    let mut sc = setup(RITUAL);
    sc.card(A, Battlefield, "Test Scar Flask");
    let land = sc.card(A, Hand, "Island");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(words.contains("only one more spell this turn"), "{words}");
    s.cast("Test Scar Flash")
        .pass_all()
        .cast(NAME)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).mana_pool.amounts[ManaType::Red.index()], 7);
    assert_eq!(remaining(&s), [1]);
    s.pass().cast("Test Scar Flash").pass_all();
    assert_eq!(remaining(&s), [1]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Scar Flash");
        assert_eq!(remaining(g), [0]);
        assert!(!g.can_cast("Test Scar Flash"));
        g.pass()
            .cast("Test Scar Silence")
            .target("Test Scar Flash")
            .pass_all();
        assert!(!g.can_cast("Test Scar Flash"));
        g.pick("land", |_, o| *o == OptionDesc::PlayLand { card: land });
        g.activate("Test Scar Flask").pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert_eq!(g.st.player(B).life, 41);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_stricter_limit_applies_and_new_effects_do_not_reset_older_limits() {
    for law in [false, true] {
        let mut sc = setup(RITUAL);
        if law {
            sc.card(B, Battlefield, "Test Scar Edict");
        } else {
            sc.card(A, Hand, NAME);
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all();
        if !law {
            s.cast(NAME).pay().pass_all();
            assert_eq!(remaining(&s), [0, 1]);
        }
        assert!(!s.can_cast("Test Scar Flash"));
    }
}
#[test]
fn resolution_casts_share_the_limit_and_cleanup_clears_it() {
    for n in [1, 2] {
        let ritual = RITUAL.replace(
            "CheckSVar$ Total",
            &format!("CheckSVar$ Total | SVarCompare$ GE{n}"),
        );
        let mut sc = setup(&ritual);
        sc.card(A, Hand, "Test Scar Pages");
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pay()
            .pass_all()
            .cast("Test Scar Pages")
            .pay()
            .pass_all();
        if n == 2 {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            s.pick(
                "cast",
                |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Scar Flash"),
            )
            .pass_all();
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(!s.can_cast("Test Scar Flash"));
        assert_eq!(remaining(&s), [0]);
        for _ in 0..20 {
            if s.st.turn.active == B {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass_all(),
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    s.respond(Response::Pick(vec![]))
                }
                other => panic!("{other:?}"),
            };
        }
        assert_eq!(s.st.turn.active, B);
        assert!(remaining(&s).is_empty());
        s.pass();
        assert!(s.can_cast("Test Scar Flash"));
    }
}
#[test]
fn reject_a_different_watcher_threshold_controller_or_duration() {
    for bad in [
        RITUAL.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        RITUAL.replace("CheckSVar$ Total", "CheckSVar$ Total | SVarCompare$ LE1"),
        RITUAL.replace("Remembered$Amount", "Number$1"),
        RITUAL.replace("TriggeredCard", "Self"),
        RITUAL.replace("Triggers$ Count", "Triggers$ Count | Duration$ Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

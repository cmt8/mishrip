//! D-1765. A real cast can have a controller other than the card's owner.
use card_model::CardType::Artifact;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LOAN: &str = "Name:Test Temporary Lease\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Exile | ValidTgts$ Opponent | ChangeType$ Card | ChangeNum$ 1 | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Grant\n\
SVar:Grant:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Play | Duration$ Permanent | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
SVar:Play:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | MayLookAt$ You\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const GRANT: &str = "Name:Test Metal Workshop\nManaCost:5\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddType$ Artifact | Description$ Text.\nOracle:Text.";
const WOLF: &str = "Name:Test Paper Wolf\nManaCost:1 G\nTypes:Creature Wolf\nPT:2/1\nOracle:";
const REDUCE: &str = "Name:Test Price\nManaCost:1\nTypes:Enchantment\nS:Mode$ ReduceCost | ValidCard$ Artifact | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Price\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantBeCast | ValidCard$ Artifact | Caster$ You | Description$ Text.\nOracle:Text.";

fn borrow(controller: PlayerId, grant: &str, price: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[grant, WOLF, LOAN, price], &[]),
        1765,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    let id = sc.card(B, Library, "Test Paper Wolf");
    sc.card(A, Hand, "Test Temporary Lease");
    sc.card(controller, Battlefield, "Test Metal Workshop");
    sc.cards(A, Battlefield, &["Test Price", "Forest"]);
    if price == STOP {
        sc.card(A, Battlefield, "Forest");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Temporary Lease")
        .target_player(B)
        .pass_all()
        .pick("borrow", |_, o| *o == OptionDesc::Card { card: id });
    s
}

#[test]
fn both_players_can_change_the_spell_but_only_control_matters_as_it_enters() {
    for controller in [A, B] {
        let mut s = borrow(controller, GRANT, REDUCE);
        let ex = s.st.zones.exile[0];
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("cast", |_, o| *o == OptionDesc::CastSpell { card: ex })
                .pay();
            let spell = g.st.stack.last().unwrap().id;
            let o = g.st.object(spell);
            assert_eq!((o.owner, o.controller), (B, A));
            assert!(chars(&g.st, spell).is(Artifact));
            g.pass_all();
            let wolf = *g.st.zones.battlefield.last().unwrap();
            assert_eq!(chars(&g.st, wolf).is(Artifact), controller == A);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn previews_respect_bans_grants_to_spells_alone_and_explicit_ownership() {
    let subset = GRANT
        .replace("Creature.YouCtrl", "Permanent.nonLand+YouCtrl")
        .replace("Zone$ All", "Zone$ Battlefield,Stack");
    let owner = GRANT.replace("Creature.YouCtrl", "Creature.YouOwn");
    for controller in [A, B] {
        for (grant, qualifies) in [
            (GRANT, true),
            (subset.as_str(), controller == A),
            (owner.as_str(), controller == B),
        ] {
            for price in [REDUCE, STOP] {
                let s = borrow(controller, grant, price);
                let card = s.st.zones.exile[0];
                assert_eq!(
                    s.has(|_, o| *o == OptionDesc::CastSpell { card }),
                    qualifies == (price == REDUCE),
                    "{controller:?}: {grant} with {price}"
                );
            }
        }
    }
}

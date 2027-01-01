//! D-618. See docs/rules-notes/d618-graveyard-control.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::controller_of, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Echo Gate";
const GATE: &str = "Name:Test Echo Gate\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Accept | TriggerDescription$ Text.\n\
 SVar:Accept:AB$ ChangeZone | Cost$ PayLife<3> | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Defined$ TriggeredNewCardLKICopy | WithCountersType$ FINALITY\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.OppCtrl | TriggerZones$ Battlefield | Execute$ Take | TriggerDescription$ Text.\n\
 SVar:Take:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Defined$ TriggeredNewCardLKICopy | UnlessCost$ PayLife<3> | UnlessPayer$ TriggeredCardController | WithCountersType$ FINALITY\n\
 Oracle:Whenever a creature you control dies, you may pay 3 life. If you do, return that card under your control with a finality counter on it.\\nWhenever a creature an opponent controls dies, they may pay 3 life. If they don't, return that card under your control with a finality counter on it.";
const GIFT: &str = "Name:Test Meteor Shower\nManaCost:0\nTypes:Sorcery\nK:Gift\n\
 SVar:GiftAbility:DB$ Draw | Defined$ Promised | GiftDescription$ a card\n\
 A:SP$ DestroyAll | ValidCards$ Creature | RememberDestroyed$ True | SubAbility$ Restore | SpellDescription$ Text.\n\
 SVar:Restore:DB$ ChangeZone | ConditionZone$ Stack | ConditionPresent$ Card.Self+PromisedGift | ConditionCompare$ EQ1 | ChangeType$ Creature.!token+IsRemembered+YouOwn | ChangeNum$ 1 | Hidden$ True | Mandatory$ True | Origin$ Graveyard | Destination$ Battlefield | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Gift a card\\nDestroy all creatures. If the gift was promised, return a creature card put into your graveyard this way to the battlefield under your control.";
const DESTROY: &str = "Name:Test Night Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const FOX: &str = "Name:Test Night Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const PET: &str = "Test Night Fox";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GATE, GIFT, FOX, DESTROY], &[]),
        618,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Hand,
        &["Test Night Dust", "Test Night Dust", "Test Meteor Shower"],
    );
    sc
}
#[test]
fn previous_controller_pays_and_the_trigger_controller_receives_the_creature() {
    for owner in [A, B] {
        for pay in [false, true] {
            let mut sc = scene();
            let gate = sc.card(A, Battlefield, NAME);
            let fox = sc.card(owner, Battlefield, PET);
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(gate)).join(" ");
            assert_eq!(text.matches("finality counter").count(), 2, "{text}");
            s.cast("Test Night Dust")
                .target_object(fox)
                .pass_all()
                .pass_all();
            assert_eq!(s.who(), owner);
            assert!(
                player_view(&s.st, if owner == A { B } else { A })
                    .decision
                    .is_none()
            );
            let n = s.events.len();
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.pick("payment", |_, o| {
                    *o == if pay {
                        OptionDesc::Accept
                    } else {
                        OptionDesc::Decline
                    }
                })
                .pay();
                assert_eq!(g.st.player(owner).life, if pay { 37 } else { 40 });
                if pay == (owner == A) {
                    let card = g.find(owner, Battlefield, PET).unwrap();
                    assert_eq!(controller_of(&g.st, card), A);
                    assert_eq!(g.st.object(card).counters_of(CounterKind::FINALITY), 1);
                    g.cast("Test Night Dust").target_object(card).pass_all();
                    assert!(g.find(owner, Exile, PET).is_some());
                    assert!(g.st.stack.is_empty());
                } else {
                    assert!(g.find(owner, Graveyard, PET).is_some());
                }
            }
            assert_eq!(&s.events[n..], saved.events);
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn only_the_promised_gift_allows_the_destroyed_creature_back() {
    for promise in [true, false] {
        let mut sc = scene();
        let old = sc.card(A, Graveyard, PET);
        let mine = sc.card(A, Battlefield, PET);
        sc.card(B, Battlefield, PET);
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Meteor Shower").unwrap())).join(" ");
        assert!(text.contains("put into your graveyard this way"), "{text}");
        s.cast("Test Meteor Shower");
        assert!(matches!(s.kind(), ChoiceKind::Gift(_)));
        s.pick("gift", |_, o| {
            *o == if promise {
                OptionDesc::Player { player: B }
            } else {
                OptionDesc::Decline
            }
        })
        .pass_all();
        if s.kind() != ChoiceKind::Priority {
            assert!(promise);
            assert_eq!(s.options().len(), 1);
            assert!(!s.has(|_, o| *o == OptionDesc::Card { card: old }));
            s.pick("return", |_, _| true);
        }
        assert_eq!(s.st.zones.hands[B.index()].len(), usize::from(promise));
        assert!(s.st.zones.graveyards[A.index()].contains(&old));
        assert!(s.find(B, Graveyard, PET).is_some());
        assert!(!s.st.still_there(mine));
        let now = s.find(A, Battlefield, PET);
        assert_eq!(now.is_some(), promise);
        if let Some(id) = now {
            assert_eq!(controller_of(&s.st, id), A);
        }
    }
}
#[test]
fn abbreviated_oracle_cannot_hide_a_different_controller_or_a_counter_mismatch() {
    for bad in [
        GATE.replace(" | GainControl$ True", ""),
        GATE.replacen(" | GainControl$ True", "", 1),
        GATE.replace("FINALITY", "CHARGE"),
        GIFT.replace("+IsRemembered", ""),
        GIFT.replace("+YouOwn", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

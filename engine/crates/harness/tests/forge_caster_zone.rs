//! D-386. Invented games. See docs/rules-notes/d386-caster-zone.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Moor Bell\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card.!wasCastFromTheirHand | ValidActivatingPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const PLAY: &str = "Name:Test Moor Bell\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card.wasCastFromExile+!token | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 T:Mode$ LandPlayed | Origin$ Exile | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | Execute$ Reward | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 3\nOracle:Whenever you play a card from exile, gain 3 life.";
const SHOW: &str = "Name:Test Moor Trail\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant | SpellDescription$ Text.\n\
 SVar:Grant:DB$ Effect | StaticAbilities$ Play | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Play:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\nOracle:Exile the top card of your library. Until end of turn, you may play that card.";
const GIFT: &str = "Name:Test Moor Gift\nManaCost:0\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TUTOR: &str = "Name:Test Moor Tutor\nManaCost:0\nTypes:Creature Cat Wizard\nPT:1/3\n\
 K:ETBReplacement:Other:Enter\nSVar:Enter:DB$ AlterAttribute | Attributes$ Prepared | SpellDescription$ Text.\n\
 AlternateMode:Prepare\nOracle:Text.\n\nALTERNATE\n\nName:Test Moor Lesson\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(watcher: &str, top: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watcher, SHOW, GIFT, TUTOR], &[]),
        386,
    );
    sc.turn(P, Step::PrecombatMain);
    sc.library(P, top, 8);
    sc.library(Q, "Forest", 8);
    sc
}

fn hits(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id))
}

#[test]
fn their_hand_belongs_to_the_caster_even_when_a_different_player_watches() {
    for (property, hand) in [
        ("!wasCastFromTheirHand", false),
        ("wasCastFromTheirHand", true),
        ("wasCastFromTheirGraveyard", false),
    ] {
        let watch = WATCH.replace("!wasCastFromTheirHand", property);
        let mut sc = setup(&watch, "Forest");
        let id = sc.card(Q, Battlefield, "Test Moor Bell");
        sc.card(P, Hand, "Test Moor Gift");
        let mut s = Script::new(sc.build());
        if property.starts_with('!') {
            let text = rules_text(s.st.card_def(id)).join(" ");
            assert!(
                text.contains("an opponent casts a spell from anywhere other than their hand"),
                "{text}"
            );
        }
        s.cast("Test Moor Gift").pay();
        assert_eq!(hits(&s, id), usize::from(hand));
        if hand {
            s.pass_all();
        }
        s.pass_all().cast_with("Test Moor Gift").pay();
        assert_eq!(hits(&s, id), 1);
        if !hand {
            s.pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(Q).life, 43);
    }
}

#[test]
fn a_card_played_from_exile_can_be_a_spell_or_a_land() {
    for top in ["Test Moor Gift", "Forest"] {
        let mut sc = setup(PLAY, top);
        let id = sc.card(P, Battlefield, "Test Moor Bell");
        sc.card(P, Hand, "Test Moor Trail");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("cast a card from exile") && text.contains("play a land from exile"),
            "{text}"
        );
        s.cast("Test Moor Trail").pay().pass_all();
        assert_eq!(hits(&s, id), 0);
        if top == "Forest" {
            let card = s.find(P, Exile, top).unwrap();
            s.pick("play", |_, o| *o == OptionDesc::PlayLand { card });
        } else {
            s.cast(top).pay();
        }
        assert_eq!(hits(&s, id), 1);
        s.pass_all();
        assert_eq!(s.st.player(P).life, 43);
    }
}

#[test]
fn casting_a_copy_in_exile_counts_as_a_spell_but_never_a_card_even_in_history() {
    for only_cards in [true, false] {
        let watch = WATCH
            .replace(
                "!wasCastFromTheirHand",
                if only_cards {
                    "wasCastFromExile+!token"
                } else {
                    "wasCastFromExile"
                },
            )
            .replace(
                "ValidActivatingPlayer$ Opponent",
                "ValidActivatingPlayer$ You | ActivatorThisTurnCast$ EQ1",
            );
        let mut sc = setup(&watch, "Test Moor Gift");
        let bell = sc.card(P, Battlefield, "Test Moor Bell");
        sc.cards(P, Hand, &["Test Moor Tutor", "Test Moor Trail"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Moor Tutor")
            .pay()
            .pass_all()
            .cast("Test Moor Lesson")
            .pay();
        assert_eq!(hits(&s, bell), usize::from(!only_cards));
        if !only_cards {
            s.pass_all();
        }
        s.pass_all();
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.cast("Test Moor Trail")
                .pay()
                .pass_all()
                .cast("Test Moor Gift")
                .pay();
            assert_eq!(g.st.stack.len(), 1 + usize::from(only_cards));
            if only_cards {
                g.pass_all();
            }
            g.pass_all();
            assert_eq!(g.st.player(P).life, 45);
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn unsupported_origins_and_copies_remain_blocked() {
    for bad in [
        WATCH.replace("TheirHand", "TheirExile"),
        WATCH.replace("TheirHand", "TheirSideboard"),
        WATCH.replace("SpellCast", "SpellCastOrCopy"),
        PLAY.replace("+!token", "+token"),
        PLAY.replace("wasCastFromExile", "!wasCastFromExile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

//! D-250. Invented scripts for the reviewed field semantics.
//! See docs/rules-notes/d250-reviewed-imports.md.
use card_model::Keyword;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::forge_test_catalog;
use harness::script::Script;

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CAPTAIN: &str = "Name:Test Banner Captain\nManaCost:0\nTypes:Legendary Creature Human\nPT:2/2\nK:Haste\nOracle:Haste";

fn game(extra: &[&str]) -> Scenario {
    let mut cards = vec![CAPTAIN];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        250,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==id),
    );
}

#[test]
fn subtype_union_reaches_kindred_and_gives_a_changeling_one_bonus() {
    let source = "Name:Test Hollow Walker\nManaCost:0\nTypes:Creature Zombie\nPT:1/3\n\
        S:Mode$ Continuous | Affected$ Zombie.Other+YouCtrl,Skeleton.YouCtrl | AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Deathtouch | Description$ Text.\nOracle:Text.";
    let song = "Name:Test Hollow Hymn\nManaCost:0\nTypes:Kindred Enchantment Zombie\nOracle:";
    let both =
        "Name:Test Hollow Twins\nManaCost:0\nTypes:Creature Zombie Skeleton\nPT:2/2\nOracle:";
    let all = "Name:Test Hollow Echo\nManaCost:0\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
    let mut sc = game(&[source, song, both, all]);
    let me = sc.card(A, Zone::Battlefield, "Test Hollow Walker");
    let eligible = sc.cards(
        A,
        Zone::Battlefield,
        &["Test Hollow Twins", "Test Hollow Echo"],
    );
    let noncreature = sc.card(A, Zone::Battlefield, "Test Hollow Hymn");
    let opponent = sc.card(B, Zone::Battlefield, "Test Hollow Echo");
    let s = Script::new(sc.build());
    for id in eligible {
        let c = chars(&s.st, id);
        assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
        assert!(c.has(Keyword::Deathtouch));
    }
    assert!(chars(&s.st, noncreature).has(Keyword::Deathtouch));
    assert!(!chars(&s.st, opponent).has(Keyword::Deathtouch));
    assert!(!chars(&s.st, me).has(Keyword::Deathtouch));
}

#[test]
fn only_the_commander_controller_sees_the_entry_and_attack() {
    let watch = "Name:Test Banner Watch\nManaCost:0\nTypes:Enchantment\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.IsCommander+YouCtrl | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
        T:Mode$ Attacks | ValidCard$ Card.IsCommander+YouCtrl | TriggerZones$ Battlefield | Execute$ Heal | Secondary$ True | TriggerDescription$ Text.\n\
        SVar:Heal:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    let take = "Name:Test Banner Recall\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChangeZone | ValidTgts$ Creature.OppCtrl | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | SpellDescription$ Text.\nOracle:Return target creature card from an opponent's graveyard to the battlefield under your control.";
    let mut sc = game(&[watch, take]);
    for p in [A, B] {
        sc.card(p, Zone::Battlefield, "Test Banner Watch");
    }
    let body = sc.commander(B, Zone::Graveyard, "Test Banner Captain");
    sc.card(A, Zone::Hand, "Test Banner Recall");
    let mut s = Script::new(sc.build());
    s.cast("Test Banner Recall")
        .target_object(body)
        .pay()
        .pass_all()
        .pass_all();
    let taken = s.find(B, Zone::Battlefield, "Test Banner Captain").unwrap();
    assert_eq!(chars(&s.st, taken).controller, A);
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (41, 40));
    attack(&mut s, taken);
    s.pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (42, 40));
}

#[test]
fn moving_equipment_does_not_redirect_an_attack_trigger() {
    let gear = "Name:Test Traveling Sash\nManaCost:0\nTypes:Artifact Equipment\n\
        A:AB$ Attach | Cost$ 0 | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\n\
        T:Mode$ Attacks | ValidCard$ Card.EquippedBy | TriggerZones$ Battlefield | FirstCombat$ True | Execute$ Ready | TriggerDescription$ Text.\n\
        SVar:Ready:DB$ Untap | Defined$ TriggeredAttacker\nOracle:Text.";
    let aide = "Name:Test Banner Aide\nManaCost:0\nTypes:Creature Human\nPT:2/2\nOracle:";
    let mut sc = game(&[gear, aide]);
    let original = sc.card(A, Zone::Battlefield, "Test Banner Captain");
    let other = sc.card(A, Zone::Battlefield, "Test Banner Aide");
    let sash = sc.card(A, Zone::Battlefield, "Test Traveling Sash");
    sc.attach(sash, original);
    sc.tapped(other);
    let mut s = Script::new(sc.build());
    attack(&mut s, original);
    assert!(s.st.object(original).tapped);
    s.activate("Test Traveling Sash")
        .target_object(other)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, sash).attached_to, Some(other));
    s.pass_all();
    assert!(!s.st.object(original).tapped);
    assert!(s.st.object(other).tapped);
}

#[test]
fn mandatory_return_cannot_be_declined_or_take_an_opponents_card() {
    let spell = "Name:Test Banner Muster\nManaCost:0\nTypes:Sorcery\n\
      A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | ChangeNum$ 1 | Hidden$ True | Mandatory$ True | SpellDescription$ Text.\nOracle:Return a creature card from your graveyard to the battlefield.";
    let mut sc = game(&[spell]);
    sc.card(A, Zone::Hand, "Test Banner Muster");
    let options = sc.cards(
        A,
        Zone::Graveyard,
        &["Test Banner Captain", "Test Banner Captain"],
    );
    sc.card(B, Zone::Graveyard, "Test Banner Captain");
    let mut s = Script::new(sc.build());
    s.cast("Test Banner Muster").pay().pass_all();
    assert!(matches!(
        s.decision().prim,
        engine_core::decision::Primitive::PickN { min: 1, max: 1 }
    ));
    assert_eq!(s.options().len(), 2);
    for id in &options {
        assert!(s.has(|_, o| *o == OptionDesc::Card { card: *id }));
    }
    s.pick("one", |_, o| *o == OptionDesc::Card { card: options[0] });
    assert!(
        s.find(A, Zone::Battlefield, "Test Banner Captain")
            .is_some()
    );
    assert_eq!(s.st.object(options[1]).zone, Zone::Graveyard);
}

#[test]
fn a_player_target_can_choose_self_but_an_opponent_target_cannot() {
    use engine_core::stack::Target;
    for who in ["Player", "Opponent"] {
        let spell = format!(
            "Name:Test Banner Hex\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ {who} | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text."
        );
        let mut sc = game(&[&spell]);
        sc.card(A, Zone::Hand, "Test Banner Hex");
        let mut s = Script::new(sc.build());
        s.cast("Test Banner Hex");
        assert_eq!(
            s.has(|_, o| *o
                == OptionDesc::Target {
                    target: Target::Player(A)
                }),
            who == "Player"
        );
        s.target_player(B).pay().pass_all();
        assert_eq!(s.st.player(B).life, 38);
    }
}

#[test]
fn only_your_creature_can_receive_the_pump_and_drawing_requires_toxic() {
    let pump = "Name:Test Fever Bloom\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature.YouCtrl | NumAtt$ +2 | NumDef$ +2 | SubAbility$ Reward | SpellDescription$ Text.\nSVar:Reward:DB$ Draw | ConditionDefined$ Targeted | ConditionPresent$ Card.withToxic\nOracle:Target creature you control gets +2/+2 until end of turn. If it has toxic, draw a card.";
    let elf =
        "Name:Test Spores\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nK:Toxic:3\nOracle:Toxic 3.";
    for toxic in [true, false] {
        let mut sc = game(&[pump, elf]);
        sc.card(A, Zone::Hand, "Test Fever Bloom");
        let a = sc.card(A, Zone::Battlefield, "Test Spores");
        let b = sc.card(A, Zone::Battlefield, "Test Banner Captain");
        let other = sc.card(B, Zone::Battlefield, "Test Spores");
        let mut s = Script::new(sc.build());
        s.cast("Test Fever Bloom");
        assert_eq!(s.options().len(), 2);
        assert!(!s.options().contains(&OptionDesc::Target {
            target: engine_core::stack::Target::Object(other)
        }));
        let target = if toxic { a } else { b };
        s.target_object(target).pay().pass_all();
        assert_eq!(s.st.zones.hands[0].len(), usize::from(toxic));
        assert_eq!(chars(&s.st, target).power, Some(if toxic { 3 } else { 4 }));
    }
}

//! D-142. See docs/rules-notes/d142-comparisons.md.
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const GUIDE: &str =
    "Name:Test Quarry Scout\nManaCost:1 U\nTypes:Creature Human Scout\nPT:1/3\nOracle:";
const AID: &str = "Name:Test Strong Tonic\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene(cards: &[&str], config: GameConfig) -> Scenario {
    let n = config.num_players;
    let mut sc = Scenario::new(config, forge_test_catalog(cards, &[]), 142);
    for i in 0..n {
        sc.library(PlayerId(i), "Forest", 10);
    }
    sc.cards(
        P,
        Zone::Battlefield,
        &["Island", "Island", "Island", "Island"],
    );
    sc.turn(P, Step::PrecombatMain);
    sc
}

fn gate(left: &str, comparison: &str, right: &str) -> String {
    format!(
        "Name:Test Tin Gate\nManaCost:U\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ T | CheckSVar$ X | SVarCompare$ {comparison}Y | LifeAmount$ 1 | SpellDescription$ Text.\n\
        SVar:X:{left}\nSVar:Y:{right}\nOracle:Text."
    )
}

fn active(s: &Script) -> bool {
    s.has(|s,o| matches!(o, OptionDesc::ActivateAbility {source,..} if s.name(*source)=="Test Tin Gate"))
}

// CR 103.4, 602.5. Use the starting total of this game. The same
// ability requires 27 life in constructed and 47 in Commander.
#[test]
fn cr_103_4_starting_life_in_two_formats() {
    let card = gate("Count$YourLifeTotal", "GE", "Count$YourStartingLife/Plus.7");
    for cfg in [GameConfig::commander(3), GameConfig::constructed_1v1()] {
        let starting = cfg.starting_life;
        let mut sc = scene(&[&card, AID], cfg);
        sc.life(P, starting + 6);
        sc.card(P, Zone::Battlefield, "Test Tin Gate");
        sc.card(P, Zone::Hand, "Test Strong Tonic");
        let mut s = Script::new(sc.build());
        assert!(!active(&s));
        s.cast("Test Strong Tonic").pay().pass_all();
        assert!(active(&s));
        s.activate("Test Tin Gate").pay().pass_all();
        assert_eq!(s.st.player(P).life, starting + 8);
    }
}

// CR 107.1b. Twice current life versus starting life is the same
// boundary as half starting life rounded down, even for odd starts.
#[test]
fn cr_107_1b_half_life_rounding() {
    for card in [
        gate(
            "Count$YourLifeTotal/Times.2",
            "LE",
            "Count$YourStartingLife",
        ),
        gate(
            "Count$YourLifeTotal",
            "LE",
            "Count$YourStartingLife/HalfDown",
        ),
    ] {
        let mut cfg = GameConfig::commander(3);
        cfg.starting_life = 41;
        let mut sc = scene(&[&card, AID], cfg);
        sc.life(P, 20);
        sc.card(P, Zone::Battlefield, "Test Tin Gate");
        sc.card(P, Zone::Hand, "Test Strong Tonic");
        let mut s = Script::new(sc.build());
        assert!(active(&s));
        s.cast("Test Strong Tonic").pay().pass_all();
        assert!(!active(&s));
    }
}

// CR 611.3a, 613.4c. Update the modifier as life changes.
#[test]
fn cr_611_3a_life_threshold_in_layers() {
    let card = "Name:Test Stone Bridge\nManaCost:U\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl | CheckSVar$ Now | SVarCompare$ GEStart | AddPower$ 2 | Description$ Text.\n\
        SVar:Now:Count$YourLifeTotal\nSVar:Start:Count$YourStartingLife\nOracle:Text.";
    let mut sc = scene(&[card, GUIDE, AID], GameConfig::commander(3));
    sc.life(P, 39);
    sc.card(P, Zone::Battlefield, "Test Stone Bridge");
    let id = sc.card(P, Zone::Battlefield, "Test Quarry Scout");
    sc.card(P, Zone::Hand, "Test Strong Tonic");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, id).power, Some(1));
    s.cast("Test Strong Tonic").pay().pass_all();
    assert_eq!(chars(&s.st, id).power, Some(3));
}

// CR 608.2c. A branch decides once, when reached. Equality picks the
// second path even when it immediately changes the answer.
#[test]
fn cr_608_2c_branch_compares_on_resolution() {
    let card = "Name:Test Scale of Plenty\nManaCost:U\nTypes:Instant\n\
        A:SP$ Branch | BranchConditionSVar$ L | BranchConditionSVarCompare$ GTS | TrueSubAbility$ Draw | FalseSubAbility$ Gain | SpellDescription$ Text.\n\
        SVar:Draw:DB$ Draw | NumCards$ 1\nSVar:Gain:DB$ GainLife | LifeAmount$ 3\n\
        SVar:L:Count$YourLifeTotal\nSVar:S:Count$YourStartingLife\nOracle:Text.";
    for respond in [false, true] {
        let mut sc = scene(&[card, AID], GameConfig::commander(3));
        sc.cards(
            P,
            Zone::Hand,
            &["Test Scale of Plenty", "Test Strong Tonic"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Scale of Plenty").pay();
        if respond {
            s.cast("Test Strong Tonic").pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(P).life, if respond { 41 } else { 43 });
        assert_eq!(
            s.st.zones.libraries[P.index()].len(),
            if respond { 9 } else { 10 }
        );
    }
}

// CR 102.3, 608.2c. Independent conditions on successive links. A
// different opponent can satisfy each. Two tied hands never add up.
#[test]
fn cr_102_3_life_permanents_and_hands_are_compared_separately() {
    let card = "Name:Test Kind Relief\nManaCost:U\nTypes:Sorcery\n\
        A:SP$ GainLife | ConditionCheckSVar$ L | ConditionSVarCompare$ GTMyLife | LifeAmount$ 2 | SubAbility$ More | SpellDescription$ Text.\n\
        SVar:More:DB$ GainLife | ConditionCheckSVar$ C | ConditionSVarCompare$ GTMyCreatures | LifeAmount$ 4 | SubAbility$ Draw\n\
        SVar:Draw:DB$ Draw | ConditionCheckSVar$ H | ConditionSVarCompare$ GTMyHand | NumCards$ 1\n\
        SVar:L:PlayerCountOpponents$HighestLifeTotal\nSVar:MyLife:Count$YourLifeTotal\n\
        SVar:C:PlayerCountOpponents$HighestValid Creature.YouCtrl\nSVar:MyCreatures:Count$Valid Creature.YouCtrl\n\
        SVar:H:PlayerCountOpponents$HighestCardsInHand\nSVar:MyHand:Count$CardsInYourHand\nOracle:Text.";
    for (life, hand) in [(40, 1), (41, 1), (40, 2), (41, 2)] {
        let mut sc = scene(&[card, GUIDE], GameConfig::commander(3));
        sc.life(Q, life);
        sc.card(R, Zone::Battlefield, "Test Quarry Scout");
        sc.cards(P, Zone::Hand, &["Test Kind Relief", "Forest"]);
        sc.card(Q, Zone::Hand, "Forest");
        for _ in 0..hand {
            sc.card(R, Zone::Hand, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Kind Relief").pay().pass_all();
        assert_eq!(s.st.player(P).life, if life > 40 { 46 } else { 44 });
        assert_eq!(s.st.zones.hands[P.index()].len(), hand);
    }
}

// CR 603.4. The opponent with less life no longer has less when
// the original ability would resolve.
#[test]
fn cr_603_4_opponent_with_less_life() {
    let card = "Name:Test Library Auditor\nManaCost:U\nTypes:Creature Fish\nPT:1/2\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | CheckSVar$ L | SVarCompare$ GTO | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.\n\
        SVar:Gift:DB$ GainLife | LifeAmount$ 4\nSVar:L:Count$YourLifeTotal\nSVar:O:PlayerCountOpponents$LowestLifeTotal\nOracle:Text.";
    let aid = AID.replace("LifeAmount$ 1", "ValidTgts$ Player | LifeAmount$ 1");
    let mut sc = scene(&[card, &aid], GameConfig::commander(3));
    sc.life(Q, 39);
    sc.cards(
        P,
        Zone::Hand,
        &["Test Library Auditor", "Test Strong Tonic"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Library Auditor").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Strong Tonic")
        .target_player(Q)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(Q).life, 40);
    assert_eq!(s.st.player(P).life, 40);
}

fn kill(property: &str, threshold: &str) -> String {
    format!(
        "Name:Test Lens of Judgment\nManaCost:U\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | ConditionCheckSVar$ Value | ConditionSVarCompare$ LELimit | SubAbility$ Gift | SpellDescription$ Text.\n\
        SVar:Gift:DB$ GainLife | LifeAmount$ 1\nSVar:Value:Targeted${property}\nSVar:Limit:{threshold}\nOracle:Text."
    )
}

// CR 608.2b–c, 608.2h. The condition restricts the destruction,
// leaving the rest of the spell alone. A legal target need not
// satisfy this condition at casting time.
#[test]
fn cr_608_2c_only_the_conditioned_instruction_depends_on_the_count() {
    for (what, test, zone, boundary) in [
        ("CardManaCost", "Count$ValidHand Card.YouOwn", Zone::Hand, 2),
        (
            "CardPower",
            "Count$Valid Creature.YouCtrl",
            Zone::Battlefield,
            1,
        ),
        (
            "CardToughness",
            "Count$ValidGraveyard Card.YouOwn",
            Zone::Graveyard,
            3,
        ),
    ] {
        let card = kill(what, test);
        for n in [boundary - 1, boundary] {
            let mut sc = scene(&[&card, GUIDE], GameConfig::commander(3));
            let victim = sc.card(Q, Zone::Battlefield, "Test Quarry Scout");
            sc.card(P, Zone::Hand, "Test Lens of Judgment");
            for _ in 0..n {
                sc.card(P, zone, "Test Quarry Scout");
            }
            let mut s = Script::new(sc.build());
            s.cast("Test Lens of Judgment")
                .target_object(victim)
                .pay()
                .pass_all();
            assert_eq!(
                s.find(Q, Zone::Graveyard, "Test Quarry Scout").is_some(),
                n == boundary,
                "{what} / {n}"
            );
            assert_eq!(s.st.player(P).life, 41);
        }
    }
}

// CR 608.2h. Mill first. Count the cards in the graveyard only
// once the comparison is reached.
#[test]
fn cr_608_2h_mill_before_comparing() {
    let card = "Name:Test Quarry Collapse\nManaCost:U\nTypes:Sorcery\n\
        A:SP$ Mill | NumCards$ 2 | SubAbility$ Kill | SpellDescription$ Text.\n\
        SVar:Kill:DB$ Destroy | ValidTgts$ Creature | ConditionCheckSVar$ M | ConditionSVarCompare$ LEG\n\
        SVar:M:Targeted$CardManaCost\nSVar:G:Count$ValidGraveyard Card.YouOwn\nOracle:Text.";
    let mut sc = scene(&[card, GUIDE], GameConfig::commander(3));
    let victim = sc.card(Q, Zone::Battlefield, "Test Quarry Scout");
    sc.card(P, Zone::Hand, "Test Quarry Collapse");
    let mut s = Script::new(sc.build());
    s.cast("Test Quarry Collapse")
        .target_object(victim)
        .pay()
        .pass_all()
        .keep_graveyard_order();
    assert!(s.find(Q, Zone::Graveyard, "Test Quarry Scout").is_some());
}

// CR 202.3e, 701.6. The cost of the spell on the stack includes X.
#[test]
fn cr_202_3e_mana_value_includes_chosen_x_on_stack() {
    let spell = "Name:Test Measured Tonic\nManaCost:X U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
    let counter = "Name:Test Measured Denial\nManaCost:U\nTypes:Instant\n\
        A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | ConditionCheckSVar$ M | ConditionSVarCompare$ LEV | SpellDescription$ Text.\n\
        SVar:M:Targeted$CardManaCost\nSVar:V:Count$Valid Permanent.YouCtrl$GreatestCardManaCost\nOracle:Text.";
    for x in [1, 2] {
        let mut sc = scene(&[counter, spell, GUIDE], GameConfig::commander(3));
        sc.card(P, Zone::Battlefield, "Test Quarry Scout");
        sc.cards(
            P,
            Zone::Hand,
            &["Test Measured Tonic", "Test Measured Denial"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Measured Tonic").x(x).pay();
        let id = s.st.stack.last().unwrap().id;
        s.cast("Test Measured Denial")
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), if x == 1 { 0 } else { 1 });
        if x == 2 {
            s.pass_all();
            assert_eq!(s.st.player(P).life, 42);
        }
    }
}

#[test]
fn refuse_undefined_mismatched_or_ambiguous_comparisons() {
    let spell = kill("CardPower", "Count$ValidGraveyard Card.YouOwn");
    let activation = gate("Count$YourLifeTotal", "GE", "Count$YourStartingLife/Plus.5");
    for card in [
        activation.replace("GEY", "GEMissing"),
        activation.replace("GEY", "YYX"),
        activation.replace("GEY", "GT4294967295"),
        activation.replace("Plus.5", "Minus.1"),
        gate("Targeted$CardManaCost", "LE", "Count$CardsInYourHand"),
        gate(
            "PlayerCountOpponents$HighestValid Land.YouCtrl",
            "GT",
            "Count$Valid Creature.YouCtrl",
        ),
        gate(
            "Count$YourLifeTotal",
            "GT",
            "PlayerCountOpponents$HighestCardsInHand",
        ),
        spell.replace("ValidTgts$ Creature", "ValidTgts$ Land"),
        spell.replace(
            "ValidTgts$ Creature",
            "ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1",
        ),
        spell.replace(
            "ValidTgts$ Creature",
            "ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2",
        ),
        spell.replace("LELimit", "GELimit"),
        kill("CardManaCost", "Count$ValidHand Creature.OppOwn"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// CR 608.2b, 608.2h. A legal card in a graveyard is not a
// battlefield object, but still has a mana value.
#[test]
fn cr_608_2h_graveyard_target() {
    let card = "Name:Test Borrowed Timepiece\nManaCost:U\nTypes:Artifact\n\
        A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | ValidTgts$ Creature.OppCtrl | ConditionCheckSVar$ M | ConditionSVarCompare$ LEC | SpellDescription$ Put that card onto the battlefield under your control if it qualifies.\n\
        SVar:M:Targeted$CardManaCost\nSVar:C:Count$Valid Scout.YouCtrl\nOracle:{T}: Put that card onto the battlefield under your control if it qualifies.";
    for n in [1, 2] {
        let mut sc = scene(&[card, GUIDE], GameConfig::commander(3));
        let target = sc.card(Q, Zone::Graveyard, "Test Quarry Scout");
        sc.card(P, Zone::Battlefield, "Test Borrowed Timepiece");
        for _ in 0..n {
            sc.card(P, Zone::Battlefield, "Test Quarry Scout");
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Borrowed Timepiece")
            .target_object(target)
            .pay()
            .pass_all();
        let new = s.find(Q, Zone::Battlefield, "Test Quarry Scout");
        assert_eq!(new.is_some(), n == 2);
        if let Some(id) = new {
            assert_eq!(chars(&s.st, id).controller, P);
        }
    }
}

// CR 604.3. This definition works on a card in a graveyard as
// well. The largest opponent hand determines the value.
#[test]
fn cr_604_3_largest_hand() {
    let card = "Name:Test Counting Scout\nManaCost:U\nTypes:Creature Human Scout\nPT:*/*\n\
        S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | SetToughness$ X | Description$ Text.\n\
        SVar:X:PlayerCountOpponents$HighestCardsInHand\nOracle:Text.";
    let mut sc = scene(&[card], GameConfig::commander(3));
    let a = sc.card(P, Zone::Battlefield, "Test Counting Scout");
    let b = sc.card(P, Zone::Graveyard, "Test Counting Scout");
    sc.cards(P, Zone::Hand, &["Forest", "Forest", "Forest"]);
    sc.cards(Q, Zone::Hand, &["Forest", "Forest"]);
    sc.card(R, Zone::Hand, "Forest");
    let s = Script::new(sc.build());
    for id in [a, b] {
        let c = chars(&s.st, id);
        assert_eq!((c.power, c.toughness), (Some(2), Some(2)));
    }
}

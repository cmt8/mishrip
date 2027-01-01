//! D-854. CR 603.12a. Reflexive triggers after token creation.
use card_model::describe::rules_text_in;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HOST: &str = "Name:Test Gift Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/3\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Own | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Own:DB$ Token | TokenScript$ test_gift_food | RememberOriginalTokens$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ ImmediateTrigger | Execute$ Other | TriggerAmount$ Remembered$Amount | SubAbility$ Clean | SpellDescription$ Text.\n\
SVar:Other:DB$ Token | ValidTgts$ Opponent | TokenOwner$ Targeted | TokenScript$ test_gift_food | TokenTapped$ True\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Hit | TriggerDescription$ Text.\n\
SVar:Hit:DB$ DealDamage | Defined$ TriggeredDefendingPlayer | NumDmg$ N\n\
SVar:N:Count$Valid Artifact.ControlledBy TriggeredDefendingPlayer\n\
Oracle:At the beginning of your upkeep, you may create a Food token. When you do, target opponent creates a tapped Food token.\\nWhenever this creature attacks, it deals damage to defending player equal to the number of artifacts they control.";
const FEAST: &str = "Name:Test Gift Feast\nManaCost:0\nTypes:Instant\n\
A:SP$ Token | TokenAmount$ 2 | TokenScript$ test_gift_food | TokenOwner$ You | RememberOriginalTokens$ True | SubAbility$ Offer | SpellDescription$ Text.\n\
SVar:Offer:DB$ ImmediateTrigger | TriggerAmount$ Remembered$Amount/DivideEvenlyDown.2 | Execute$ Reward | SubAbility$ Clean | TriggerDescription$ Text.\n\
SVar:Reward:DB$ Tap | ValidTgts$ Creature.OppCtrl\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Create two Food tokens. When you do, tap target creature an opponent controls.";
const GROW: &str = "Name:Test Gift Sage\nManaCost:0\nTypes:Creature Elf\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Own | TriggerDescription$ Text.\n\
SVar:Own:DB$ Token | TokenScript$ test_gift_food | TokenOwner$ You | RememberOriginalTokens$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ ImmediateTrigger | TriggerAmount$ Remembered$Amount | Execute$ Grow | SubAbility$ Clean | TriggerDescription$ Text.\n\
SVar:Grow:DB$ Pump | ValidTgts$ Creature.YouCtrl | NumAtt$ +X | NumDef$ +X\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$Valid Food.YouCtrl\nOracle:When this creature enters, create a Food token. When you do, target creature you control gets +1/+1 until end of turn for each Food you control.";
const TOKENS: [(&str, &str); 2] = [
    (
        "test_gift_food",
        "Name:Test Gift Bread\nManaCost:no cost\nTypes:Artifact Food\nOracle:",
    ),
    (
        "test_gift_rat",
        "Name:Test Gift Rat\nManaCost:no cost\nTypes:Creature Rat\nPT:1/1\nColors:black\nOracle:",
    ),
];
const STONE: &str = "Name:Test Gift Stone\nManaCost:0\nTypes:Artifact\nOracle:";
const BREAK: &str = "Name:Test Gift Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(change: Option<&str>) -> Scenario {
    let mut defs = vec![HOST, FEAST, GROW, STONE, BREAK];
    let replacement;
    if let Some(result) = change {
        replacement = format!(
            "Name:Test Gift Maker\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Edit | Description$ Text.\nSVar:Edit:DB$ ReplaceToken | Type$ {result}\nOracle:Text."
        );
        defs.push(&replacement);
    }
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&defs, &TOKENS),
        854,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    if change.is_some() {
        sc.card(A, Battlefield, "Test Gift Maker");
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &["Test Gift Feast", "Test Gift Break", "Test Gift Sage"],
    );
    sc
}
fn food(s: &Script, p: PlayerId) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.st.object(*id).owner == p && s.name(*id) == "Test Gift Bread")
        .collect()
}
fn upkeep(change: Option<&str>) -> (Script, ObjectId) {
    let mut sc = scene(change);
    sc.turn(C, Step::End);
    let host = sc.card(A, Battlefield, "Test Gift Bear");
    let mut s = Script::new(sc.build());
    let text = rules_text_in(s.st.card_def(host), &|key| {
        s.st.catalog.find(key).map(|t| s.st.catalog.get(t))
    })
    .join(" ");
    assert!(
        text.contains("you may create")
            && text.contains("When you do, target opponent creates a tapped")
            && text.contains("defending player"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    (s, host)
}
#[test]
fn decline_or_replace_original_means_no_followup() {
    let (mut s, _) = upkeep(None);
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(s.st.stack.is_empty() && food(&s, A).is_empty());
    let (mut s, _) = upkeep(Some("ReplaceToken | TokenScript$ test_gift_rat"));
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Battlefield, "Test Gift Rat").is_some());
    assert!(s.st.stack.is_empty() && food(&s, A).is_empty());
}
#[test]
fn unrelated_extra_token_does_not_repeat_and_only_the_opponent_gets_a_tapped_token() {
    let (mut s, host) = upkeep(Some("AddToken | Amount$ 1 | TokenScript$ test_gift_rat"));
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Battlefield, "Test Gift Rat").is_some());
    assert!(!s.st.object(food(&s, A)[0]).tapped);
    assert_eq!(s.options().len(), 2);
    s.target_player(C);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Gift Break")
        .target_object(host)
        .pass_all()
        .pass_all();
    assert!(food(&s, B).is_empty());
    assert!(s.st.object(food(&s, C)[0]).tapped);
}
#[test]
fn each_doubled_trigger_chooses_a_target_and_survives_a_save() {
    let (mut s, _) = upkeep(Some("Amount"));
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(food(&s, A).len(), 2);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0])).target_player(C);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.target_player(B);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().pass_all();
        for p in [B, C] {
            assert_eq!(food(g, p).len(), 1);
            assert!(g.st.object(food(g, p)[0]).tapped);
        }
    }
    assert_eq!(&s.events[mark..], saved.events.as_slice());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn one_trigger_per_complete_pair_and_none_can_undo_the_tokens() {
    let mut s = Script::new(scene(None).build());
    s.cast("Test Gift Feast").pass_all();
    assert_eq!(food(&s, A).len(), 2);
    assert!(s.st.stack.is_empty());
    let mut sc = scene(Some("Amount"));
    let x = sc.card(B, Battlefield, "Test Gift Bear");
    let y = sc.card(C, Battlefield, "Test Gift Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Gift Feast").pass_all();
    assert_eq!(food(&s, A).len(), 4);
    s.respond(Response::Order(vec![0, 1]))
        .target_object(x)
        .target_object(y);
    s.pass_all().pass_all();
    for id in [x, y] {
        assert!(s.st.object(id).tapped);
    }
}
#[test]
fn reflexive_pump_counts_food_when_it_resolves() {
    for remove in [true, false] {
        let mut s = Script::new(scene(None).build());
        s.cast("Test Gift Sage").pass_all().pass_all();
        let sage = s.find(A, Battlefield, "Test Gift Sage").unwrap();
        s.target_object(sage);
        if remove {
            let bread = food(&s, A)[0];
            s.cast("Test Gift Break").target_object(bread).pass_all();
        }
        s.pass_all();
        assert_eq!(chars(&s.st, sage).power, Some(if remove { 1 } else { 2 }));
    }
}
#[test]
fn defending_players_artifacts_are_counted_at_resolution() {
    let mut sc = scene(None);
    let bear = sc.card(A, Battlefield, "Test Gift Bear");
    sc.cards(B, Battlefield, &["Test Gift Stone"; 3]);
    let stone = sc.card(C, Battlefield, "Test Gift Stone");
    sc.card(C, Battlefield, "Test Gift Stone");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: bear,
            defender: C,
        }
    });
    s.cast("Test Gift Break")
        .target_object(stone)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(C).life, 39);
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn memory_must_be_local_and_group_size_must_match() {
    for bad in [
        HOST.replace(
            "RememberOriginalTokens$ True",
            "RememberOriginalTokens$ False",
        ),
        HOST.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        HOST.replace("Execute$ Other", "Execute$ Other | RememberEach$ True"),
        HOST.replace("TriggerAmount$ Remembered$Amount", "TriggerAmount$ 2"),
        HOST.replace(
            "RememberOriginalTokens$",
            "TokenOwner$ Opponent | RememberOriginalTokens$",
        ),
        FEAST.replace("DivideEvenlyDown.2", "DivideEvenlyDown.3"),
        FEAST.replace("TokenAmount$ 2", "TokenAmount$ 0"),
        FEAST.replace(
            "TriggerAmount$",
            "ConditionPresent$ Creature | TriggerAmount$",
        ),
    ] {
        let tokens = TOKENS.map(|(k, v)| (k.to_string(), v.to_string()));
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
#[test]
fn the_spell_itself_is_a_legal_target_for_a_later_graveyard_trigger() {
    let spell=FEAST.replace("DB$ Tap | ValidTgts$ Creature.OppCtrl","DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | TargetMin$ 0 | TargetMax$ 2 | ValidTgts$ Card")
        .replace("tap target creature an opponent controls.","exile up to two target cards from graveyards.");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&spell, STONE], &TOKENS),
        854,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Gift Feast");
    sc.card(B, Graveyard, "Test Gift Stone");
    let mut s = Script::new(sc.build());
    s.cast("Test Gift Feast").pass_all();
    assert_eq!(s.options().len(), 2);
    s.target("Test Gift Feast")
        .target("Test Gift Stone")
        .pass_all();
    assert!(s.find(A, Exile, "Test Gift Feast").is_some());
    assert!(s.find(B, Exile, "Test Gift Stone").is_some());
}

use super::*;

pub(super) fn deserialize_effects_one_or_many<'de, D>(
    deserializer: D,
) -> Result<Vec<BehaviorEffect>, D::Error>
where
    D: Deserializer<'de>,
{
    struct EffectsVisitor;

    impl<'de> Visitor<'de> for EffectsVisitor {
        type Value = Vec<BehaviorEffect>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("null, a single BehaviorEffect object, or an array of BehaviorEffect")
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some(item) = seq.next_element::<BehaviorEffect>()? {
                out.push(item);
            }
            Ok(out)
        }

        fn visit_map<M: de::MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
            let eff = BehaviorEffect::deserialize(de::value::MapAccessDeserializer::new(map))?;
            Ok(vec![eff])
        }
    }

    deserializer.deserialize_any(EffectsVisitor)
}

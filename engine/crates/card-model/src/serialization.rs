//! Shared wire-format support for saved card and game records.

/// D-2519. An omitted field in a derived struct calls `skip_field`,
/// which is part of the existing replay hash. For a *new* extension
/// there was no such marker in older games. Emit its value only when
/// present, leaving the old fields and their markers in their old order.
///
/// Leave off trailing extensions only. An omitted extension before a
/// present one needs a marker so that equal values in different positions
/// are distinguishable in the hash. JSON skips both kinds of absent fields.
///
/// List the fields in serialization order. The predicates run on
/// borrowed fields. Destructure exhaustively so adding a field cannot
/// silently omit it from saves. Deserialization still uses serde defaults.
/// A legacy field can keep an alternate key using `as "key"` and a
/// custom serialization using `with path::ToBorrowedWrapper`.
#[doc(hidden)]
#[macro_export]
macro_rules! serialize_with_extensions {
    (@key $field:ident as $rename:literal) => { $rename };
    (@key $field:ident) => { stringify!($field) };
    ($name:ident {
        fields: [$($old:ident $(as $rename:literal)? $(with $wrapper:path)? $(=> $include:expr)?),+ $(,)?],
        added: [$($new:ident => $present:expr),+ $(,)?] $(,)?
    }) => {
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                use serde::ser::SerializeStruct;
                let Self { $($old,)+ $($new,)+ } = self;
                $(let $old = Some($old)$(.filter(|_| $include))?$(.map($wrapper))?;)+
                $(let $new = ($present).then_some($new);)+
                let mut remaining = 0 $(+ usize::from($new.is_some()))+;
                let len = remaining $(+ usize::from($old.is_some()))+;
                let mut out = serializer.serialize_struct(stringify!($name), len)?;
                $(
                    let key = $crate::serialize_with_extensions!(@key $old $(as $rename)?);
                    if let Some(value) = $old {
                        out.serialize_field(key, &value)?;
                    } else {
                        out.skip_field(key)?;
                    }
                )+
                $(
                    if let Some(value) = $new {
                        out.serialize_field(stringify!($new), value)?;
                        remaining -= 1;
                    } else if remaining > 0 {
                        out.skip_field(stringify!($new))?;
                    }
                )+
                debug_assert_eq!(remaining, 0);
                out.end()
            }
        }
    };
}

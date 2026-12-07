//! Macros that keep the resource modules small and uniform.

/// A string enum of the API that keeps working when the API adds a value.
///
/// Generates the listed variants plus `Unknown(String)`, with `as_str`, `Display`, `From<&str>`, `From<String>`,
/// `Serialize` and `Deserialize`. An unknown value is kept as is, so it can be read, logged and sent back.
macro_rules! string_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $( $(#[$variant_meta:meta])* $variant:ident = $value:literal ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        $vis enum $name {
            $( $(#[$variant_meta])* $variant, )+
            /// A value this version of the SDK does not know yet.
            Unknown(String),
        }

        impl $name {
            /// The value as the API spells it.
            pub fn as_str(&self) -> &str {
                match self {
                    $( Self::$variant => $value, )+
                    Self::Unknown(value) => value,
                }
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                match value {
                    $( $value => Self::$variant, )+
                    other => Self::Unknown(other.to_owned()),
                }
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                match value.as_str() {
                    $( $value => Self::$variant, )+
                    _ => Self::Unknown(value),
                }
            }
        }

        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                <String as ::serde::Deserialize>::deserialize(deserializer).map(Self::from)
            }
        }
    };
}

/// The parameters of one API call: a `#[non_exhaustive]` struct with a constructor and one chainable setter per
/// optional field, so a new optional field is never a breaking change.
///
/// ```ignore
/// params! {
///     /// Parameters of `payments().create(..)`.
///     pub struct CreatePayment {
///         // Optional section: fields that `new(..)` takes. Sent as they are.
///         required {
///             /// Doc of the field.
///             payment_method: PaymentMethodInput,
///         }
///         // Optional section: optional fields that are NOT part of the JSON body (`#[serde(skip)]`).
///         // The resource sends them itself, usually with `Request::query_param`.
///         query {
///             /// Owning account; defaults to the account of the API key.
///             account_id: String,
///         }
///         // Optional fields: stored as `Option<T>`, left out of the request while unset.
///         /// Minor units.
///         amount: i64,
///         /// Write `Option<T>` for a field the API also accepts as `null`: the setter then takes
///         /// `Some(value)` to set it and `None` to send an explicit `null`.
///         description: Option<String>,
///     }
/// }
/// ```
///
/// Only doc comments are allowed on fields. Put `#[serde(rename_all = "...")]` on the struct when the API
/// spells the keys differently; a field named after a keyword is written `r#type` and is sent as `type`.
macro_rules! params {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            required { $($required:tt)* }
            query { $($query:tt)* }
            $($optional:tt)*
        }
    ) => {
        params!(@build [$(#[$meta])*] $vis $name { $($required)* } { $($query)* } { $($optional)* });
    };
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            required { $($required:tt)* }
            $($optional:tt)*
        }
    ) => {
        params!(@build [$(#[$meta])*] $vis $name { $($required)* } { } { $($optional)* });
    };
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            query { $($query:tt)* }
            $($optional:tt)*
        }
    ) => {
        params!(@build [$(#[$meta])*] $vis $name { } { $($query)* } { $($optional)* });
    };
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            $($optional:tt)*
        }
    ) => {
        params!(@build [$(#[$meta])*] $vis $name { } { } { $($optional)* });
    };

    // No required fields: `new()` takes nothing and the struct is `Default`.
    (@build [$(#[$meta:meta])*] $vis:vis $name:ident { }
        { $( $(#[$query_meta:meta])* $query:ident : $query_ty:ty ),* $(,)? }
        { $( $(#[$field_meta:meta])* $field:ident : $field_ty:ty ),* $(,)? }
    ) => {
        #[derive(Debug, Clone, Default, PartialEq, ::serde::Serialize)]
        #[non_exhaustive]
        $(#[$meta])*
        $vis struct $name {
            $( $(#[$query_meta])* #[serde(skip)] pub $query: Option<$query_ty>, )*
            $( $(#[$field_meta])* #[serde(skip_serializing_if = "Option::is_none")] pub $field: Option<$field_ty>, )*
        }

        impl $name {
            /// Starts with every field unset.
            pub fn new() -> Self {
                Self::default()
            }

            params!(@setters $( $(#[$query_meta])* $query : $query_ty, )* $( $(#[$field_meta])* $field : $field_ty, )*);
        }
    };

    (@build [$(#[$meta:meta])*] $vis:vis $name:ident
        { $( $(#[$required_meta:meta])* $required:ident : $required_ty:ty ),+ $(,)? }
        { $( $(#[$query_meta:meta])* $query:ident : $query_ty:ty ),* $(,)? }
        { $( $(#[$field_meta:meta])* $field:ident : $field_ty:ty ),* $(,)? }
    ) => {
        #[derive(Debug, Clone, PartialEq, ::serde::Serialize)]
        #[non_exhaustive]
        $(#[$meta])*
        $vis struct $name {
            $( $(#[$required_meta])* pub $required: $required_ty, )+
            $( $(#[$query_meta])* #[serde(skip)] pub $query: Option<$query_ty>, )*
            $( $(#[$field_meta])* #[serde(skip_serializing_if = "Option::is_none")] pub $field: Option<$field_ty>, )*
        }

        impl $name {
            /// Starts from the required fields, with every optional field unset.
            pub fn new($( $required: impl Into<$required_ty> ),+) -> Self {
                Self {
                    $( $required: $required.into(), )+
                    $( $query: None, )*
                    $( $field: None, )*
                }
            }

            params!(@setters $( $(#[$query_meta])* $query : $query_ty, )* $( $(#[$field_meta])* $field : $field_ty, )*);
        }
    };

    (@setters $( $(#[$field_meta:meta])* $field:ident : $field_ty:ty, )*) => {
        $(
            $(#[$field_meta])*
            pub fn $field(mut self, value: impl Into<$field_ty>) -> Self {
                self.$field = Some(value.into());
                self
            }
        )*
    };
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    string_enum! {
        /// Test enum.
        pub enum Color {
            /// Red.
            Red = "RED",
            /// Green.
            Green = "GREEN",
        }
    }

    params! {
        /// No required fields.
        pub struct ListThings {
            query {
                /// Query only.
                account_id: String,
            }
            /// Page.
            page: u32,
            /// Keyword field.
            r#type: String,
            /// Nullable.
            note: Option<String>,
        }
    }

    params! {
        /// Required fields.
        #[serde(rename_all = "camelCase")]
        pub struct CreateThing {
            required {
                /// Name.
                display_name: String,
                /// Color.
                color: Color,
            }
            /// Tags.
            tag_list: Vec<String>,
        }
    }

    #[test]
    fn string_enums_keep_unknown_values() {
        assert_eq!(serde_json::from_value::<Color>(json!("RED")).unwrap(), Color::Red);
        let unknown: Color = serde_json::from_value(json!("BLUE")).unwrap();
        assert_eq!(unknown, Color::Unknown("BLUE".into()));
        assert_eq!(serde_json::to_value(&unknown).unwrap(), json!("BLUE"));
        assert_eq!(Color::from("GREEN"), Color::Green);
        assert_eq!(Color::Green.to_string(), "GREEN");
    }

    #[test]
    fn params_leave_out_unset_fields_and_query_fields() {
        assert_eq!(serde_json::to_value(ListThings::new()).unwrap(), json!({}));

        let params = ListThings::new().account_id("acc_1").page(2u32).r#type("card").note(None);
        assert_eq!(params.account_id.as_deref(), Some("acc_1"));
        assert_eq!(serde_json::to_value(&params).unwrap(), json!({ "page": 2, "type": "card", "note": null }));

        let params = ListThings::new().note(Some("hello".to_owned()));
        assert_eq!(serde_json::to_value(&params).unwrap(), json!({ "note": "hello" }));
    }

    #[test]
    fn params_take_required_fields_in_new() {
        let params = CreateThing::new("Blue box", Color::Red).tag_list(["a".to_owned()]);
        assert_eq!(
            serde_json::to_value(&params).unwrap(),
            json!({ "displayName": "Blue box", "color": "RED", "tagList": ["a"] })
        );
    }
}

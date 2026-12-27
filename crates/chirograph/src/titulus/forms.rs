use super::*;

impl ActionFormV1 {
    pub fn new(schema: impl Into<String>) -> Self {
        Self {
            schema: schema.into(),
            fields: Vec::new(),
        }
    }

    pub fn with_field(mut self, field: ActionFormFieldV1) -> Self {
        self.fields.push(field);
        self
    }

    pub fn validate(&self) -> Result<(), ActionFormError> {
        if self.schema.trim().is_empty() {
            return Err(ActionFormError::EmptyFormSchema);
        }
        let mut names = BTreeSet::new();
        for field in &self.fields {
            if field.name.trim().is_empty() {
                return Err(ActionFormError::EmptyFieldName);
            }
            if field.name == "schema" {
                return Err(ActionFormError::ReservedFieldName);
            }
            if !names.insert(field.name.clone()) {
                return Err(ActionFormError::DuplicateField(field.name.clone()));
            }
            if field.label.trim().is_empty() {
                return Err(ActionFormError::EmptyFieldLabel(field.name.clone()));
            }
            if field.choices.is_empty() {
                return Err(ActionFormError::EmptyChoices(field.name.clone()));
            }
            let mut values = BTreeSet::new();
            for choice in &field.choices {
                if choice.value.trim().is_empty() {
                    return Err(ActionFormError::EmptyChoiceValue(field.name.clone()));
                }
                if choice.label.trim().is_empty() {
                    return Err(ActionFormError::EmptyChoiceLabel(field.name.clone()));
                }
                if !values.insert(choice.value.clone()) {
                    return Err(ActionFormError::DuplicateChoiceValue {
                        field: field.name.clone(),
                        value: choice.value.clone(),
                    });
                }
            }
        }
        Ok(())
    }

    pub fn compose_payload(
        &self,
        expected_schema: &str,
        values: &BTreeMap<String, String>,
    ) -> Result<Vec<u8>, ActionFormError> {
        self.validate()?;
        if self.schema != expected_schema {
            return Err(ActionFormError::SchemaMismatch {
                expected: expected_schema.to_string(),
                form: self.schema.clone(),
            });
        }

        for name in values.keys() {
            if !self.fields.iter().any(|field| field.name == *name) {
                return Err(ActionFormError::UnknownField(name.clone()));
            }
        }
        for field in &self.fields {
            let value = values.get(&field.name);
            if field.required && value.is_none_or(|value| value.is_empty()) {
                return Err(ActionFormError::MissingField(field.name.clone()));
            }
            let Some(value) = value else {
                continue;
            };
            if !field.choices.iter().any(|choice| choice.value == *value) {
                return Err(ActionFormError::InvalidChoice {
                    field: field.name.clone(),
                    value: value.clone(),
                });
            }
        }

        #[derive(Serialize)]
        struct Payload<'a> {
            schema: &'a str,
            #[serde(flatten)]
            values: &'a BTreeMap<String, String>,
        }

        crate::wire::encode(&Payload {
            schema: &self.schema,
            values,
        })
        .map_err(|error| ActionFormError::Encode(error.to_string()))
    }

    pub fn values_schema(&self) -> Result<serde_json::Value, ActionFormError> {
        self.validate()?;
        let mut properties = serde_json::Map::new();
        for field in &self.fields {
            let mut offered: Vec<serde_json::Value> = field
                .choices
                .iter()
                .map(|choice| choice.value.as_str().into())
                .collect();
            if !field.required {
                offered.push(serde_json::Value::Null);
            }
            properties.insert(field.name.clone(), serde_json::json!({ "enum": offered }));
        }
        let required: Vec<&str> = self
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect();
        Ok(serde_json::json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        }))
    }

    pub fn compose_payload_json(
        &self,
        expected_schema: &str,
        values: &serde_json::Value,
    ) -> Result<Vec<u8>, ActionFormError> {
        let object = values
            .as_object()
            .ok_or(ActionFormError::ValuesNotAnObject)?;
        let mut exact = BTreeMap::new();
        for (name, value) in object {
            match value {
                serde_json::Value::String(value) => {
                    exact.insert(name.clone(), value.clone());
                },
                serde_json::Value::Null if self.fields.iter().any(|field| field.name == *name) => {
                },
                serde_json::Value::Null => return Err(ActionFormError::UnknownField(name.clone())),
                other => {
                    return Err(ActionFormError::InvalidChoice {
                        field: name.clone(),
                        value: other.to_string(),
                    });
                },
            }
        }
        self.compose_payload(expected_schema, &exact)
    }
}

impl ActionFormFieldV1 {
    pub fn choice(
        name: impl Into<String>,
        label: impl Into<String>,
        choices: impl IntoIterator<Item = ActionFormChoiceV1>,
    ) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            description: String::new(),
            required: true,
            choices: choices.into_iter().collect(),
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn optional(mut self) -> Self {
        self.required = false;
        self
    }
}

impl ActionFormChoiceV1 {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            description: None,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

use crate::Firebase;
use crate::constants::{
    END_AT, EQUAL_TO, EXPORT, FORMAT, LIMIT_TO_FIRST, LIMIT_TO_LAST, ORDER_BY, SHALLOW, START_AT,
};
use std::collections::HashMap;
use url::Url;

#[derive(Debug, Clone)]
pub struct Params {
    pub uri: Url,
    pub params: HashMap<String, String>,
    base_query: Vec<(String, String)>,
    client: reqwest::Client,
}

impl Params {
    pub fn new(uri: Url) -> Self {
        Self::with_client(uri, reqwest::Client::new())
    }

    pub(crate) fn with_client(uri: Url, client: reqwest::Client) -> Self {
        let base_query = uri
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();

        Self {
            uri,
            params: HashMap::new(),
            base_query,
            client,
        }
    }

    pub fn set_params(&mut self) {
        self.uri.set_query(None);

        let mut sorted_params: Vec<(&String, &String)> = self.params.iter().collect();
        sorted_params.sort_by_key(|(k, _)| *k);

        if self.base_query.is_empty() && sorted_params.is_empty() {
            return;
        }

        let mut query_pairs = self.uri.query_pairs_mut();
        for (k, v) in &self.base_query {
            if !self.params.contains_key(k) {
                query_pairs.append_pair(k, v);
            }
        }
        for (k, v) in sorted_params {
            query_pairs.append_pair(k, v);
        }
    }

    pub fn add_param<T>(&mut self, key: &str, value: T) -> &mut Self
    where
        T: ToString,
    {
        self.params.insert(key.to_string(), value.to_string());
        self.set_params();

        self
    }

    pub fn order_by(&mut self, key: &str) -> &mut Params {
        self.add_param(ORDER_BY, key)
    }

    pub fn limit_to_first(&mut self, count: u32) -> &mut Params {
        self.add_param(LIMIT_TO_FIRST, count)
    }

    pub fn limit_to_last(&mut self, count: u32) -> &mut Params {
        self.add_param(LIMIT_TO_LAST, count)
    }

    pub fn start_at(&mut self, index: u32) -> &mut Params {
        self.add_param(START_AT, index)
    }

    pub fn end_at(&mut self, index: u32) -> &mut Params {
        self.add_param(END_AT, index)
    }

    pub fn equal_to(&mut self, value: u32) -> &mut Params {
        self.add_param(EQUAL_TO, value)
    }

    pub fn shallow(&mut self, flag: bool) -> &mut Params {
        self.add_param(SHALLOW, flag)
    }

    pub fn format(&mut self) -> &mut Params {
        self.add_param(FORMAT, EXPORT)
    }

    pub fn finish(&self) -> Firebase {
        Firebase::from_parts(self.uri.clone(), self.client.clone())
    }
}

#[cfg(test)]
mod tests {
    use crate::Firebase;
    use crate::params::Params;
    use url::Url;

    #[test]
    fn check_params() {
        let mut param = Params::new(Url::parse("https://github.com/emreyalvac").unwrap());
        param
            .params
            .insert("param_1".to_owned(), "value_1".to_owned());
        param
            .params
            .insert("param_2".to_owned(), "value_2".to_owned());
        param.set_params();

        assert_eq!(
            param.uri.as_str(),
            "https://github.com/emreyalvac?param_1=value_1&param_2=value_2"
        );
    }

    #[test]
    fn chained_params_do_not_duplicate() {
        let firebase = Firebase::new("https://myfirebase.firebaseio.com")
            .unwrap()
            .at("users")
            .with_params()
            .start_at(1)
            .order_by("name")
            .equal_to(5)
            .limit_to_first(10)
            .finish();

        assert_eq!(
            firebase.get_uri(),
            "https://myfirebase.firebaseio.com/users.json?equalTo=5&limitToFirst=10&orderBy=name&startAt=1"
        );
    }

    #[test]
    fn params_preserve_auth_query() {
        let firebase = Firebase::auth("https://myfirebase.firebaseio.com", "secret_key")
            .unwrap()
            .at("users")
            .with_params()
            .order_by("age")
            .limit_to_last(3)
            .shallow(true)
            .format()
            .finish();

        assert_eq!(
            firebase.get_uri(),
            "https://myfirebase.firebaseio.com/users.json?auth=secret_key&format=export&limitToLast=3&orderBy=age&shallow=true"
        );
    }

    #[test]
    fn overwriting_param_replaces_value() {
        let firebase = Firebase::new("https://myfirebase.firebaseio.com")
            .unwrap()
            .with_params()
            .start_at(1)
            .start_at(2)
            .end_at(10)
            .finish();

        assert_eq!(
            firebase.get_uri(),
            "https://myfirebase.firebaseio.com/?endAt=10&startAt=2"
        );
    }
}

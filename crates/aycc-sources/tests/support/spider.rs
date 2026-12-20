use std::io;

use aycc_engine::{Allowance, Failure, Response};
use spider::page::Page;
use spider::reqwest::{redirect, retry};
use spider::tokio::{runtime, time};
use spider::{Client, ClientBuilder};

pub(super) struct Adapter {
    client: Client,
    runtime: runtime::Runtime,
}

impl Adapter {
    pub(super) fn new() -> io::Result<Self> {
        let client = ClientBuilder::new()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .retry(retry::never())
            .build()
            .map_err(io::Error::other)?;
        let runtime = runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        Ok(Self { client, runtime })
    }

    pub(super) fn get(&self, url: &str, remaining: Allowance) -> Result<Response, Failure> {
        self.runtime.block_on(async {
            let page = time::timeout(remaining.time, Page::new_page(url, &self.client))
                .await
                .map_err(|_| Failure::Limit(aycc_core::Resource::Duration))?;
            Ok(Response {
                status: page.status_code.as_u16(),
                body: page.get_bytes().cloned().unwrap_or_default(),
            })
        })
    }
}

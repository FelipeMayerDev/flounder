use std::sync::mpsc::channel;

use egui_kittest::{Harness, kittest::Queryable};
use flounder::api::{Member, State};
use flounder::backend::{Cmd, Msg, Worker};
use flounder::model::{Category, Date, Entry, Kind, Person};
use flounder_mobile::app::{Conexao, MobileApp, Tab};

#[test]
fn exige_pareamento_e_exibe_o_estado_autenticado() {
    let app = MobileApp::load(None);
    assert!(app.sessao.is_none());
    assert!(app.data.entries.is_empty());
    assert!(app.budgets.is_empty());

    let mut ui = Harness::builder()
        .with_size([390.0, 1100.0])
        .build_eframe(|cc| {
            flounder::widgets::install(&cc.egui_ctx);
            app
        });
    ui.run();
    ui.get_by_label("Conectar");

    let (tx, comandos) = channel();
    let (respostas, rx) = channel();
    let app = ui.state_mut();
    app.sessao = Some(Conexao {
        me: Some("client-2".into()),
        worker: Some(Worker {
            client: "client-2".into(),
            tx,
            rx,
            pending: 0,
        }),
        ..Default::default()
    });
    let vencimento = format!("{:04}-{:02}-09", app.y, app.m);
    let state = State {
        me: 1,
        members: vec![
            Member {
                position: 1,
                name: "Bia".into(),
                client: "client-2".into(),
            },
            Member {
                position: 0,
                name: "Alex".into(),
                client: "client-1".into(),
            },
        ],
        cards: vec![
            serde_json::from_value(serde_json::json!({
                "id": "cartao-teste",
                "item_id": "conta-teste",
                "name": "Cartão de teste",
                "institution": "Banco Exemplo",
                "owner": 1,
                "currency": "BRL",
                "color": [10, 20, 30],
                "due_day": 31,
                "closing_day": 21,
                "bills": [{"currency": "BRL", "total": 15000, "due": vencimento}],
                "bills_available": true
            }))
            .unwrap(),
        ],
        ..Default::default()
    };
    let entry = Entry {
        id: 42,
        desc: "Conta do teste".into(),
        amount: 35000,
        date: Date::iso(&vencimento).unwrap(),
        kind: Kind::Expense,
        category: Category::Utilities,
        owner: Person::A,
        shared: true,
        paid: false,
        card: None,
        connected: None,
        imported: false,
        recurring: false,
    };
    let salario = Entry {
        id: 43,
        desc: "Salário de teste".into(),
        date: Date::iso("2026-12-05").unwrap(),
        kind: Kind::Income,
        category: Category::Salary,
        shared: false,
        recurring: true,
        owner: Person::B,
        ..entry.clone()
    };
    respostas
        .send(Msg::State(Box::new(state), vec![entry, salario]))
        .unwrap();
    ui.run();

    let app = ui.state_mut();
    assert_eq!(app.sessao.as_ref().unwrap().me.as_deref(), Some("client-2"));
    assert_eq!(app.nome_membro(1), "Bia");
    assert_eq!(app.dados.fluxo[0].entradas[0].desc, "Conta do teste");
    assert_eq!(app.dados.casa.bills[0].id, 42);
    assert_eq!(app.dados.cartoes.total_faturas_cents, 15000);
    let fatura = app
        .dados
        .pagar
        .contas
        .iter()
        .find(|conta| conta.label == "Fatura Banco Exemplo")
        .unwrap();
    let acao = fatura.acao.clone();
    app.alternar_pago(&acao);
    assert!(app.data.connected_invoices[0].paid);
    assert!(
        matches!(comandos.try_recv(), Ok(Cmd::BillPaid(bill)) if bill.card == "cartao-teste" && bill.due == vencimento && bill.paid)
    );
    assert_eq!(app.dados.cartoes.cards[0].vencimento, Date::iso(&vencimento));

    // Fevereiro não tem fatura emitida. Usa os dias compartilhados do ciclo.
    app.andar_mes(3);
    app.tab = Tab::Cartoes;
    assert_eq!(
        app.dados.cartoes.cards[0].vencimento,
        Date::iso("2027-02-28")
    );
    assert_eq!(app.dados.cartoes.cards[0].fechamento_dia, Some(21));
    ui.run();
    ui.get_by_label("Vencimento: 28/02");

    let app = ui.state_mut();
    app.andar_mes(-3);
    app.tab = Tab::Casa;
    ui.run();
    ui.get_by_label("Contas fixas");
    ui.get_by_label("Recebimentos fixos");
    ui.get_by_label("Ver Dezembro 2026").click();
    ui.run();
    assert_eq!(ui.state().m, 12);
    ui.get_by_label("Salário de teste");
    ui.get_by_label("Editar").click();
    ui.run();
    ui.get_by_label("Recorrente mensal");

    let app = ui.state_mut();
    app.sheet = None;
    app.andar_mes(1);
    ui.run();
    ui.get_by_label("Lançar").click();
    ui.run();
    assert!(
        matches!(&ui.state().sheet, Some(flounder_mobile::app::Sheet::Lancamento(f))
            if f.id == 0 && f.recurring && f.categoria == Some(Category::Salary) && f.dia == "5")
    );
}

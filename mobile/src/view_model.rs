//! Dados das telas, derivados do estado sincronizado com o backend.

use egui::Color32;
use flounder::model::{Category, Date};

#[derive(Default)]
pub struct Mes {
    pub vazio: bool,
    pub salario_cents: i64,
    /// Totais do mês (entradas, saídas) — vêm da mesma regra do desktop (`model::cash_flow`).
    pub entradas_cents: i64,
    pub saidas_cents: i64,
    pub saldo: Saldo,
    pub reserva: Option<(String, i64)>,
    pub reparticao: Vec<Reparte>,
    pub pagar: Pagar,
    pub cartoes: Cartoes,
    pub casa: Casa,
    pub fluxo: Vec<DiaFluxo>,
    /// Orçamentos do mês: (categoria, gasto de quem usa o app, limite), do mais estourado
    /// ao mais folgado (`model::budget_usage`).
    pub orcamentos: Vec<(String, i64, i64)>,
    /// Contas fixas fora da média: (descrição, valor recente, média) (`model::price_alerts`).
    pub alertas_preco: Vec<(String, i64, i64)>,
    /// Primeiro cartão (meu, conectado) que fecha em ≤ 3 dias: (banco, dias); 0 = hoje.
    pub fechamento_alerta: Option<(String, u32)>,
}

#[derive(Default)]
pub struct Saldo {
    pub centavos: i64,
    /// "19% do salário livre".
    pub pct_livre: u8,
}

pub struct Reparte {
    pub label: String,
    pub centavos: i64,
    pub pct: u8,
    pub cor: Color32,
}

#[derive(Default)]
pub struct Pagar {
    /// Dia em destaque na tira ("Contas a pagar · dia 05").
    pub dia: u8,
    pub total_cents: i64,
    /// (dia, qtd, total) da tira horizontal.
    pub dias: Vec<(u8, u8, i64)>,
    /// Contas do mês com a ação de cada uma ao marcar paga.
    pub contas: Vec<ContaPagar>,
}

#[derive(Clone)]
pub enum Acao {
    /// Lançamento simples: alterna `paid` e grava por `Cmd::Entry`.
    Entrada(u32),
    /// Fatura de cartão conectado: `Cmd::BillPaid`.
    Fatura { card: String, due: String },
    /// Conta sem ação de pagamento no backend.
    Nenhuma,
}

pub struct ContaPagar {
    pub dia: u8,
    pub label: String,
    pub total_cents: i64,
    pub paga: bool,
    pub acao: Acao,
}

#[derive(Default)]
pub struct Cartoes {
    pub total_faturas_cents: i64,
    pub cards: Vec<Cartao>,
}

pub struct Cartao {
    pub id: String,
    pub banco: String,
    pub cor: Color32,
    pub aberta: bool,
    /// "fecha em N dias" — dias até a próxima ocorrência do fechamento (0 = fecha hoje,
    /// ou sem fechamento informado — ver `fechamento_dia`).
    pub fecha_dias: u32,
    /// Dia do fechamento do ciclo; None = não informado (compras caem no mês civil).
    pub fechamento_dia: Option<u8>,
    pub vencimento: Option<Date>,
    pub fatura_label: String,
    pub total_cents: i64,
    pub compras: u32,
    /// Compras feitas no/do fechamento em diante: já caem na fatura seguinte.
    pub proximo_total_cents: i64,
    pub proximo_qtd: u32,
    /// Totais projetados dos próximos vencimentos ("dez 26", centavos), só os não zerados.
    pub proximas: Vec<(String, i64)>,
    pub disponivel_cents: i64,
    pub limite_cents: i64,
    pub paga: bool,
}

#[derive(Default)]
pub struct Casa {
    pub total_contas: u8,
    pub pendentes_qtd: u8,
    pub pendentes_total_cents: i64,
    pub bills: Vec<ContaCasa>,
    /// Acerto acumulado: > 0 = {nome[1]} deve para {nome[0]}, < 0 o contrário.
    pub saldo_acerto: i64,
    /// Acertos registrados (mais recente primeiro).
    pub acertos: Vec<Acerto>,
}

pub struct Acerto {
    pub id: String,
    pub de: usize,
    pub valor_cents: i64,
    pub dia: u8,
    pub mes: u8,
    pub ano: i32,
}

pub struct ContaCasa {
    /// Id local da entrada.
    pub id: u32,
    pub nome: String,
    pub dia: u8,
    pub total_cents: i64,
    /// "R$ ≈ 2.332,54" (conta variável).
    pub aproximado: bool,
    /// Posição do membro que pagou.
    pub pagador: usize,
    pub parte_cents: i64,
    pub paga: bool,
}

pub struct DiaFluxo {
    pub dia: u8,
    pub entradas: Vec<Entrada>,
}

pub struct Entrada {
    /// Id local da entrada.
    pub id: u32,
    pub desc: String,
    pub categoria: Category,
    pub centavos: i64,
    pub membro: usize,
    pub shared: bool,
    pub card: Option<String>,
    pub paid: bool,
}

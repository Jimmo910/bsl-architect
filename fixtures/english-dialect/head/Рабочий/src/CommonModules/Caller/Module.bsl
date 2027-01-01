Procedure Run()
    Service.Perform();
    Documents.Order.Check();
    Local();
    Shared();
    Text = "Service.Perform(";
    // Service.Perform();
    Documents.Order.CreateDocument();
    Value = Eval("1 + 1");
    Execute("Message(1)");
    Catalogs.Item.Check();
    DataProcessors.Tool.Check();
    Catalogs.Item.FindByCode("1");
EndProcedure

Procedure Local()
    Message(1);
EndProcedure

Procedure Shadow(Service)
    Service.Perform();
EndProcedure

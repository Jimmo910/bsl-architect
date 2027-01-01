#Region Public
#Region Operations
&AtClient
Procedure Run(Val Value = False, Required) Export
    For Index = 1 To 2 Do Catalogs.Items.FindByCode("1"); EndDo; Outside();
    ProceedWithCall();
EndProcedure
#EndRegion
#EndRegion
Procedure Outside()
EndProcedure

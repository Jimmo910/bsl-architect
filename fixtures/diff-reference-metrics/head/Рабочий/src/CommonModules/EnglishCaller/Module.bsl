&AtClient
Procedure Run()
    ServerStep();
    ClientStep();
    // ServerStep();
EndProcedure
&AtServerNoContext
Procedure ServerStep()
EndProcedure
&AtClient
Procedure ClientStep()
EndProcedure
&НаКлиенте
Процедура ЦиклСОбращением()
    Для Индекс = 1 По 2 Цикл ServerStep(); КонецЦикла; ServerStep();
КонецПроцедуры
